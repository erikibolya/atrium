//! P3-03 pure board projection tests: tab mapping truth tables, goal parent placement,
//! expand/collapse, filters/search, counts invariants, ordering, pagination and corrupt-link
//! tolerance.

#![allow(
    clippy::assert_is_empty,
    clippy::field_reassign_with_default,
    clippy::too_many_lines
)]

use std::collections::BTreeSet;

use atrium_core::board::{
    BoardQuery, BoardSnapshotMeta, BoardTab, BoardTabCounts, BoardTask, MAX_BOARD_SEARCH_CHARS,
    normalize_search_query, paginate_cards, paginate_children, project_board, task_needs_attention,
};
use atrium_core::{ParentGoalStatusRule, ProjectId, TaskId, TaskKind, TaskStatus};
use uuid::Uuid;

const ALL_STATUSES: [TaskStatus; 7] = [
    TaskStatus::Backlog,
    TaskStatus::Ready,
    TaskStatus::Running,
    TaskStatus::Review,
    TaskStatus::Done,
    TaskStatus::Blocked,
    TaskStatus::Cancelled,
];

fn tid(value: u128) -> TaskId {
    TaskId::new(Uuid::from_u128(value))
}

fn meta() -> BoardSnapshotMeta {
    BoardSnapshotMeta {
        project_id: ProjectId::new(Uuid::from_u128(0xABCD)),
        revision: 9,
        as_of_seq: 12,
    }
}

fn task(id: u128, status: TaskStatus) -> BoardTask {
    BoardTask {
        id: tid(id),
        parent_id: None,
        title: format!("Task {id}"),
        description: String::new(),
        status,
        kind: TaskKind::Implementation,
        priority: 0,
        needs_attention_reason: None,
        created_at_ms: 1_000 + i64::try_from(id).expect("id fits") * 1_000,
        updated_at_ms: 1_500 + i64::try_from(id).expect("id fits") * 1_000,
        revision: 1,
    }
}

fn child(id: u128, parent: u128, status: TaskStatus) -> BoardTask {
    BoardTask {
        parent_id: Some(tid(parent)),
        created_at_ms: 10_000 + i64::try_from(id).expect("id fits") * 100,
        updated_at_ms: 10_050 + i64::try_from(id).expect("id fits") * 100,
        ..task(id, status)
    }
}

fn render(tasks: &[BoardTask], query: &BoardQuery) -> atrium_core::board::BoardProjection {
    project_board(tasks, query, meta())
}

fn assert_counts_invariant(projection: &atrium_core::board::BoardProjection, query: &BoardQuery) {
    assert!(projection.tab_counts.is_consistent());
    assert_eq!(projection.total_count, projection.tab_counts.total);
    assert_eq!(projection.total_count, projection.tab_counts.sum_tabs());
    if let Some(tab) = query.tab {
        assert_eq!(
            u32::try_from(projection.cards.len()).unwrap(),
            projection.tab_counts.count(tab)
        );
        assert!(projection.cards.iter().all(|card| card.tab == tab));
    } else {
        assert_eq!(
            u32::try_from(projection.cards.len()).unwrap(),
            projection.total_count
        );
        for tab in BoardTab::ALL {
            let rendered = projection
                .cards
                .iter()
                .filter(|card| card.tab == tab)
                .count();
            assert_eq!(
                u32::try_from(rendered).unwrap(),
                projection.tab_counts.count(tab),
                "tab {tab:?}"
            );
        }
    }
}

#[test]
fn terminal_tasks_never_need_attention() {
    assert!(!task_needs_attention(
        TaskStatus::Done,
        Some("attempts_exhausted")
    ));
    assert!(!task_needs_attention(
        TaskStatus::Cancelled,
        Some("blocked reason")
    ));
    assert!(task_needs_attention(TaskStatus::Blocked, None));
    assert!(task_needs_attention(
        TaskStatus::Ready,
        Some("attempts_exhausted")
    ));
}

#[test]
fn leaf_status_mapping_and_cancelled_filter() {
    for status in ALL_STATUSES {
        let tasks = [task(1, status)];
        let query = BoardQuery::default();
        let projection = render(&tasks, &query);
        assert_counts_invariant(&projection, &query);
        assert_eq!(projection.revision, 9);
        assert_eq!(projection.as_of_seq, 12);
        assert_eq!(projection.project_id, meta().project_id);
        if status == TaskStatus::Cancelled {
            assert!(projection.cards.is_empty());
            assert_eq!(projection.tab_counts.cancelled, 0);
            assert_eq!(projection.total_count, 0);
        } else {
            let card = &projection.cards[0];
            let expected_tab = match status {
                TaskStatus::Backlog => BoardTab::Backlog,
                TaskStatus::Ready => BoardTab::Queued,
                TaskStatus::Running | TaskStatus::Review => BoardTab::InProgress,
                TaskStatus::Blocked => BoardTab::Failed,
                TaskStatus::Done => BoardTab::Done,
                TaskStatus::Cancelled => unreachable!(),
            };
            assert_eq!(card.tab, expected_tab, "{status}");
            assert_eq!(card.status, status);
            assert_eq!(card.derived_status, None);
            assert!(!card.is_goal);
            assert_eq!(card.child_count, 0);
            assert!(!card.expanded);
            assert!(card.children.is_empty());
            assert_eq!(projection.tab_counts.count(expected_tab), 1);
            assert_eq!(projection.total_count, 1);
        }

        let including = BoardQuery {
            include_cancelled: true,
            ..BoardQuery::default()
        };
        let projection = render(&tasks, &including);
        assert_counts_invariant(&projection, &including);
        assert_eq!(projection.cards.len(), 1);
        assert_eq!(projection.cards[0].status, status);
        if status == TaskStatus::Cancelled {
            assert_eq!(projection.cards[0].tab, BoardTab::Cancelled);
            assert_eq!(projection.tab_counts.cancelled, 1);
            assert_eq!(projection.total_count, 1);
        }
    }
}

#[test]
fn goal_truth_table_matches_core_rule_and_active_child_override() {
    for first in ALL_STATUSES {
        for second in ALL_STATUSES {
            let mut goal = task(100, TaskStatus::Backlog);
            goal.created_at_ms = 5_000;
            let tasks = [goal, child(101, 100, first), child(102, 100, second)];
            let mut query = BoardQuery::default();
            query.expanded.insert(tid(100));
            let projection = render(&tasks, &query);
            assert_counts_invariant(&projection, &query);
            assert_eq!(
                projection.cards.len(),
                1,
                "children never own top-level cards"
            );
            let card = &projection.cards[0];
            assert_eq!(card.id, tid(100));
            assert!(card.is_goal);
            assert!(card.expanded);
            assert_eq!(card.children.len(), 2);
            assert_eq!(card.child_count, 2);
            assert_eq!(card.children[0].status, first);
            assert_eq!(card.children[1].status, second);
            assert_eq!(card.status, TaskStatus::Backlog);

            let derived =
                ParentGoalStatusRule::derive(&[first, second]).expect("non-empty children");
            assert_eq!(card.derived_status, Some(derived));
            let active = matches!(first, TaskStatus::Running | TaskStatus::Review)
                || matches!(second, TaskStatus::Running | TaskStatus::Review);
            let expected_tab = if active {
                BoardTab::InProgress
            } else if derived == TaskStatus::Blocked {
                BoardTab::Failed
            } else if [first, second].contains(&TaskStatus::Ready) {
                BoardTab::Queued
            } else if [first, second].contains(&TaskStatus::Blocked) {
                BoardTab::Failed
            } else {
                BoardTab::Backlog
            };
            assert_eq!(
                card.tab, expected_tab,
                "children [{first}, {second}] derived {derived}"
            );
            assert_eq!(projection.tab_counts.count(expected_tab), 1);
            assert_eq!(projection.total_count, 1);

            let closed = [first, second]
                .iter()
                .filter(|status| ParentGoalStatusRule::is_closed(**status))
                .count();
            let closed_count = u32::try_from(closed).unwrap();
            assert_eq!(closed_count, card.closed_child_count);
            assert_eq!(2 - closed_count, card.open_child_count);
            let active_count = [first, second]
                .iter()
                .filter(|status| matches!(status, TaskStatus::Running | TaskStatus::Review))
                .count();
            assert_eq!(
                u32::try_from(active_count).unwrap(),
                card.active_child_count
            );
        }
    }
}

#[test]
fn cancelled_goal_is_never_projected_as_accepted() {
    let mut goal = task(200, TaskStatus::Cancelled);
    goal.created_at_ms = 99_000;
    let tasks = [
        goal,
        child(201, 200, TaskStatus::Cancelled),
        child(202, 200, TaskStatus::Done),
    ];
    let mut query = BoardQuery::default();
    query.include_cancelled = true;
    query.expanded.insert(tid(200));
    let projection = render(&tasks, &query);
    let card = &projection.cards[0];
    assert_eq!(card.status, TaskStatus::Cancelled);
    assert_eq!(card.derived_status, Some(TaskStatus::Cancelled));
    assert_eq!(card.tab, BoardTab::Cancelled);
    assert_eq!(card.child_count, 2);
    assert_eq!(card.closed_child_count, 2);
    assert_eq!(card.open_child_count, 0);
    assert_eq!(card.children[0].status, TaskStatus::Cancelled);

    let tasks = [
        task(210, TaskStatus::Cancelled),
        child(211, 210, TaskStatus::Running),
    ];
    let projection = render(&tasks, &BoardQuery::default());
    assert_eq!(projection.cards.len(), 1);
    assert_eq!(projection.cards[0].tab, BoardTab::InProgress);
    assert_eq!(
        projection.cards[0].derived_status,
        Some(TaskStatus::Backlog)
    );
}

#[test]
fn expand_collapse_children_ordering_attention_and_grandchildren_flat() {
    let mut goal = task(300, TaskStatus::Backlog);
    goal.created_at_ms = 50_000;
    let mut child_a = child(301, 300, TaskStatus::Running);
    child_a.created_at_ms = 20_000;
    let mut child_b = child(302, 300, TaskStatus::Blocked);
    child_b.created_at_ms = 20_000;
    child_b.needs_attention_reason = Some("Retry budget exhausted.".to_owned());
    let mut child_c = child(303, 300, TaskStatus::Done);
    child_c.created_at_ms = 10_000;
    child_c.needs_attention_reason = Some("  ".to_owned());
    // Grandchild chain: flattened under the root, ordered by creation/id as a descendant.
    let grandchild = child(304, 302, TaskStatus::Ready);
    let mut tasks = vec![goal, child_a, child_b, child_c, grandchild];
    tasks.reverse();

    let collapsed = render(&tasks, &BoardQuery::default());
    let card = &collapsed.cards[0];
    assert!(card.is_goal);
    assert!(!card.expanded);
    assert!(card.children.is_empty());
    assert_eq!(card.child_count, 4);
    assert_eq!(card.open_child_count, 3);
    assert_eq!(card.closed_child_count, 1);
    assert_eq!(card.active_child_count, 1);
    assert_eq!(card.attention_child_count, 1);

    let mut query = BoardQuery::default();
    query.expanded.insert(tid(300));
    query.expanded.insert(tid(301)); // expanding a child id is ignored.
    let expanded = render(&tasks, &query);
    assert_eq!(expanded.cards.len(), 1);
    let card = &expanded.cards[0];
    assert!(card.expanded);
    let child_ids: Vec<TaskId> = card.children.iter().map(|child| child.id).collect();
    assert_eq!(child_ids, vec![tid(303), tid(301), tid(302), tid(304)]);

    let child_by_id = |id: TaskId| {
        card.children
            .iter()
            .find(|child| child.id == id)
            .expect("child present")
    };
    assert!(!child_by_id(tid(301)).needs_attention);
    assert!(child_by_id(tid(302)).needs_attention);
    assert_eq!(
        child_by_id(tid(302)).needs_attention_reason.as_deref(),
        Some("Retry budget exhausted.")
    );
    assert!(
        !child_by_id(tid(303)).needs_attention,
        "blank reason is not attention"
    );
    assert_eq!(child_by_id(tid(304)).parent_id, Some(tid(302)));

    let mut leaf_query = BoardQuery::default();
    leaf_query.expanded.insert(tid(301));
    let leaf_only = render(&[task(400, TaskStatus::Backlog)], &leaf_query);
    assert!(!leaf_only.cards[0].expanded);
    assert!(leaf_only.cards[0].children.is_empty());
}

#[test]
fn filters_tab_status_kind_priority_and_counts_invariant() {
    let mut backlog = task(1, TaskStatus::Backlog);
    backlog.priority = 5;
    let mut ready = task(2, TaskStatus::Ready);
    ready.kind = TaskKind::Audit;
    ready.priority = 5;
    let mut running = task(3, TaskStatus::Running);
    running.kind = TaskKind::VisualTask;
    running.priority = 1;
    let mut review = task(4, TaskStatus::Review);
    review.kind = TaskKind::DesignStudy;
    let mut blocked = task(5, TaskStatus::Blocked);
    blocked.priority = 5;
    blocked.needs_attention_reason = Some("Blocked for review.".to_owned());
    let done = task(6, TaskStatus::Done);
    let cancelled = task(7, TaskStatus::Cancelled);
    let mut goal = task(8, TaskStatus::Backlog);
    goal.priority = 9;
    let mut tasks = vec![
        backlog,
        ready,
        running,
        review,
        blocked,
        done,
        cancelled,
        goal,
        child(20, 8, TaskStatus::Ready),
        child(21, 8, TaskStatus::Done),
        task(9, TaskStatus::Backlog),
        child(30, 9, TaskStatus::Review),
    ];
    tasks.reverse();

    let query = BoardQuery::default();
    let all = render(&tasks, &query);
    assert_eq!(all.cards.len(), 8);
    assert_eq!(all.tab_counts.backlog, 1);
    assert_eq!(all.tab_counts.queued, 2);
    assert_eq!(all.tab_counts.in_progress, 3);
    assert_eq!(all.tab_counts.failed, 1);
    assert_eq!(all.tab_counts.done, 1);
    assert_eq!(all.tab_counts.cancelled, 0);
    assert_eq!(all.total_count, 8);
    for tab in BoardTab::DEFAULT_TABS {
        let mut tab_query = BoardQuery::default();
        tab_query.tab = Some(tab);
        let projection = render(&tasks, &tab_query);
        assert_eq!(
            projection.cards.len(),
            all.tab_counts.count(tab) as usize,
            "{tab:?}"
        );
        assert!(projection.cards.iter().all(|card| card.tab == tab));
        assert_eq!(projection.tab_counts, all.tab_counts);
    }

    let mut status_query = BoardQuery::default();
    status_query.status = vec![TaskStatus::Backlog];
    let projection = render(&tasks, &status_query);
    assert_eq!(projection.cards.len(), 3);
    assert!(
        projection
            .cards
            .iter()
            .all(|card| card.status == TaskStatus::Backlog)
    );
    // Goal 9 is placed in In progress from its active child but filtered by root status.
    assert_eq!(
        projection
            .cards
            .iter()
            .filter(|card| card.tab == BoardTab::InProgress)
            .count(),
        1
    );

    let mut kind_query = BoardQuery::default();
    kind_query.kind = vec![TaskKind::Audit];
    let projection = render(&tasks, &kind_query);
    assert_eq!(projection.cards.len(), 1);
    assert_eq!(projection.cards[0].id, tid(2));
    assert_eq!(projection.total_count, 1);

    let mut priority_query = BoardQuery::default();
    priority_query.priority = Some(5);
    let projection = render(&tasks, &priority_query);
    assert_eq!(projection.cards.len(), 3);
    assert!(projection.cards.iter().all(|card| card.priority == 5));

    let mut combined = BoardQuery::default();
    combined.kind = vec![TaskKind::Implementation];
    combined.priority = Some(5);
    combined.status = vec![TaskStatus::Backlog, TaskStatus::Blocked];
    let projection = render(&tasks, &combined);
    assert_eq!(projection.cards.len(), 2);
    assert_eq!(projection.total_count, 2);

    let mut tab_failed = BoardQuery::default();
    tab_failed.tab = Some(BoardTab::Failed);
    let projection = render(&tasks, &tab_failed);
    assert_eq!(projection.cards.len(), 1);
    assert_eq!(projection.cards[0].id, tid(5));
    assert!(projection.cards[0].needs_attention);
    assert_eq!(
        projection.cards[0].needs_attention_reason.as_deref(),
        Some("Blocked for review.")
    );
    assert_eq!(projection.total_count, 8);

    let mut cancelled_query = BoardQuery::default();
    cancelled_query.include_cancelled = true;
    cancelled_query.tab = Some(BoardTab::Cancelled);
    let projection = render(&tasks, &cancelled_query);
    assert_eq!(projection.cards.len(), 1);
    assert_eq!(projection.cards[0].id, tid(7));
    assert_eq!(projection.tab_counts.cancelled, 1);
    assert_eq!(projection.total_count, 9);

    let mut tab_only_cancelled = BoardQuery::default();
    tab_only_cancelled.tab = Some(BoardTab::Cancelled);
    let projection = render(&tasks, &tab_only_cancelled);
    assert!(projection.cards.is_empty());
    assert_eq!(projection.tab_counts.cancelled, 0);
    assert_eq!(projection.total_count, 8);
}

#[test]
fn search_is_trimmed_case_insensitive_literal_and_surfaces_parents() {
    let mut a = task(1, TaskStatus::Backlog);
    a.title = "Fix Checkout Form".to_owned();
    a.description = "Adds tax handling".to_owned();
    let mut b = task(2, TaskStatus::Ready);
    b.title = "Other work".to_owned();
    b.description = "mentions checkout legacy path".to_owned();
    let mut literal = task(3, TaskStatus::Backlog);
    literal.title = "100% done_now".to_owned();
    let mut cancelled = task(4, TaskStatus::Cancelled);
    cancelled.title = "Checkout cancelled".to_owned();
    let mut goal = task(10, TaskStatus::Backlog);
    goal.title = "Unrelated goal".to_owned();
    let mut goal_child_match = child(11, 10, TaskStatus::Running);
    goal_child_match.title = "Checkout child".to_owned();
    let mut goal_child_other = child(12, 10, TaskStatus::Done);
    goal_child_other.title = "Unrelated child".to_owned();
    let mut root_match_goal = task(20, TaskStatus::Blocked);
    root_match_goal.title = "Checkout goal root".to_owned();
    let mut root_child = child(21, 20, TaskStatus::Ready);
    root_child.title = "Unrelated step".to_owned();

    let tasks = [
        a,
        b,
        literal,
        cancelled,
        goal,
        goal_child_match,
        goal_child_other,
        root_match_goal,
        root_child,
    ];

    let mut query = BoardQuery::default();
    query.q = Some("  CHECKOUT  ".to_owned());
    query.expanded.insert(tid(10));
    query.expanded.insert(tid(20));
    let projection = render(&tasks, &query);
    assert_counts_invariant(&projection, &query);
    let ids: Vec<TaskId> = projection.cards.iter().map(|card| card.id).collect();
    assert_eq!(ids, vec![tid(20), tid(10), tid(2), tid(1)]);
    assert_eq!(projection.total_count, 4);
    assert_eq!(projection.tab_counts.backlog, 1);
    assert_eq!(projection.tab_counts.queued, 2);
    assert_eq!(projection.tab_counts.in_progress, 1);
    assert_eq!(projection.tab_counts.failed, 0);

    let goal_card = projection
        .cards
        .iter()
        .find(|card| card.id == tid(10))
        .expect("goal card");
    assert_eq!(goal_card.children.len(), 1);
    assert_eq!(goal_card.children[0].id, tid(11));
    assert_eq!(goal_card.child_count, 2);
    let root_card = projection
        .cards
        .iter()
        .find(|card| card.id == tid(20))
        .expect("root match goal card");
    assert_eq!(root_card.children.len(), 1, "root match shows all children");
    assert_eq!(root_card.children[0].id, tid(21));

    let mut literal_query = BoardQuery::default();
    literal_query.q = Some("100%".to_owned());
    let projection = render(&tasks, &literal_query);
    assert_eq!(projection.cards.len(), 1);
    assert_eq!(projection.cards[0].id, tid(3));

    let mut percent = BoardQuery::default();
    percent.q = Some("%".to_owned());
    let projection = render(&tasks, &percent);
    assert_eq!(projection.cards.len(), 1);
    assert_eq!(projection.cards[0].id, tid(3));

    let mut underscore = BoardQuery::default();
    underscore.q = Some("_".to_owned());
    let projection = render(&tasks, &underscore);
    assert_eq!(projection.cards.len(), 1);
    assert_eq!(projection.cards[0].id, tid(3));

    let mut description = BoardQuery::default();
    description.q = Some("TAX".to_owned());
    let projection = render(&tasks, &description);
    assert_eq!(projection.cards.len(), 1);
    assert_eq!(projection.cards[0].id, tid(1));

    let mut blank = BoardQuery::default();
    blank.q = Some("   ".to_owned());
    let projection = render(&tasks, &blank);
    assert_eq!(projection.cards.len(), 5);

    assert_eq!(
        normalize_search_query("  abc  ").unwrap().as_deref(),
        Some("abc")
    );
    assert_eq!(normalize_search_query("   ").unwrap(), None);
    assert!(normalize_search_query(&"a".repeat(MAX_BOARD_SEARCH_CHARS)).is_ok());
    assert!(normalize_search_query(&format!("  {}  ", "a".repeat(MAX_BOARD_SEARCH_CHARS))).is_ok());
    assert_eq!(
        normalize_search_query(&"a".repeat(MAX_BOARD_SEARCH_CHARS + 1)).unwrap_err(),
        atrium_core::board::BoardQueryError::SearchTooLong
    );
}

#[test]
fn deterministic_ordering_permutation_independence_and_pagination() {
    let mut first = task(10, TaskStatus::Backlog);
    first.created_at_ms = 5_000;
    let mut second = task(11, TaskStatus::Ready);
    second.created_at_ms = 5_000;
    let mut third = task(12, TaskStatus::Running);
    third.created_at_ms = 7_000;
    let mut fourth = task(13, TaskStatus::Done);
    fourth.created_at_ms = 1_000;
    let mut fifth = task(14, TaskStatus::Blocked);
    fifth.created_at_ms = 9_000;
    let mut sixth = task(15, TaskStatus::Review);
    sixth.created_at_ms = 3_000;
    let mut seventh = task(16, TaskStatus::Backlog);
    seventh.created_at_ms = 5_000;
    let tasks = vec![
        first,
        second,
        third,
        fourth,
        fifth,
        sixth,
        seventh,
        child(30, 10, TaskStatus::Ready),
        child(31, 10, TaskStatus::Backlog),
    ];

    let query = BoardQuery::default();
    let baseline = render(&tasks, &query);
    let expected: Vec<TaskId> = vec![
        tid(14), // 9000
        tid(12), // 7000
        tid(16), // 5000 id 16
        tid(11), // 5000 id 11
        tid(10), // 5000 id 10 (goal)
        tid(15), // 3000
        tid(13), // 1000
    ];
    assert_eq!(
        baseline
            .cards
            .iter()
            .map(|card| card.id)
            .collect::<Vec<_>>(),
        expected
    );

    let mut reversed = tasks.clone();
    reversed.reverse();
    assert_eq!(render(&reversed, &query), baseline);
    let mut rotated = tasks.clone();
    rotated.rotate_left(4);
    assert_eq!(render(&rotated, &query), baseline);

    let mut collected = Vec::new();
    let mut cursor = None;
    let mut pages = 0;
    loop {
        let page = paginate_cards(baseline.cards.clone(), cursor, 2);
        pages += 1;
        assert!(page.items.len() <= 2);
        assert_eq!(page.has_more, page.next_cursor.is_some());
        let page_ids: Vec<TaskId> = page.items.iter().map(|card| card.id).collect();
        for id in &page_ids {
            assert!(!collected.contains(id), "duplicate page id {id}");
        }
        collected.extend(page_ids);
        if !page.has_more {
            assert!(page.next_cursor.is_none());
            break;
        }
        cursor = page.next_cursor;
        assert!(pages < 10);
    }
    assert_eq!(collected, expected);
    assert_eq!(pages, 4);

    let one_page = paginate_cards(baseline.cards.clone(), None, 50);
    assert_eq!(one_page.items.len(), expected.len());
    assert!(!one_page.has_more);
    assert!(one_page.next_cursor.is_none());

    let empty = paginate_cards(Vec::new(), None, 2);
    assert!(empty.items.is_empty());
    assert!(!empty.has_more);

    let goal_card = baseline
        .cards
        .iter()
        .find(|card| card.id == tid(10))
        .expect("goal card");
    let mut expanded_query = query.clone();
    expanded_query.expanded.insert(tid(10));
    let expanded = render(&tasks, &expanded_query);
    let expanded_goal = expanded
        .cards
        .iter()
        .find(|card| card.id == tid(10))
        .expect("expanded goal");
    assert_eq!(goal_card.child_count, 2);
    let children = expanded_goal.children.clone();
    let first_page = paginate_children(children.clone(), None, 1);
    assert!(first_page.has_more);
    let second_page = paginate_children(children.clone(), first_page.next_cursor, 1);
    assert!(!second_page.has_more);
    let ids: Vec<TaskId> = first_page
        .items
        .iter()
        .chain(second_page.items.iter())
        .map(|child| child.id)
        .collect();
    assert_eq!(ids, vec![tid(30), tid(31)]);
}

#[test]
fn orphan_self_parent_cycle_and_deep_chain_fallbacks_are_deterministic() {
    let orphan = BoardTask {
        parent_id: Some(tid(999)),
        title: "Orphan promoted".to_owned(),
        ..task(1, TaskStatus::Backlog)
    };
    let self_parent = BoardTask {
        parent_id: Some(tid(2)),
        title: "Self parent".to_owned(),
        ..task(2, TaskStatus::Ready)
    };
    let mut cycle_a = BoardTask {
        parent_id: Some(tid(21)),
        title: "Cycle A".to_owned(),
        ..task(20, TaskStatus::Backlog)
    };
    cycle_a.created_at_ms = 20_000;
    let mut cycle_b = BoardTask {
        parent_id: Some(tid(20)),
        title: "Cycle B".to_owned(),
        ..task(21, TaskStatus::Running)
    };
    cycle_b.created_at_ms = 21_000;
    let mut cycle_c = BoardTask {
        parent_id: Some(tid(21)),
        title: "Cycle C".to_owned(),
        ..task(22, TaskStatus::Done)
    };
    cycle_c.created_at_ms = 22_000;
    let leaf_d = BoardTask {
        parent_id: Some(tid(22)),
        ..task(23, TaskStatus::Blocked)
    };
    let tasks = vec![orphan, self_parent, cycle_a, cycle_b, cycle_c, leaf_d];
    let mut query = BoardQuery::default();
    query.expanded.insert(tid(20));
    let projection = render(&tasks, &query);
    assert_counts_invariant(&projection, &query);
    let ids: Vec<TaskId> = projection.cards.iter().map(|card| card.id).collect();
    assert_eq!(ids, vec![tid(20), tid(2), tid(1)]);
    let cycle_root = &projection.cards[0];
    assert_eq!(cycle_root.id, tid(20));
    assert!(cycle_root.is_goal);
    assert_eq!(cycle_root.tab, BoardTab::InProgress);
    assert_eq!(cycle_root.child_count, 3);
    let child_ids: Vec<TaskId> = cycle_root.children.iter().map(|child| child.id).collect();
    assert_eq!(child_ids, vec![tid(21), tid(22), tid(23)]);
    assert_eq!(projection.cards[1].tab, BoardTab::Queued);
    assert_eq!(projection.cards[2].tab, BoardTab::Backlog);
    assert_eq!(projection.total_count, 3);

    let mut reversed = tasks.clone();
    reversed.reverse();
    assert_eq!(render(&reversed, &query), projection);
}

#[test]
fn empty_snapshot_echoes_meta_and_zero_counts() {
    let query = BoardQuery {
        include_cancelled: true,
        expanded: BTreeSet::new(),
        ..BoardQuery::default()
    };
    let projection = render(&[], &query);
    assert!(projection.cards.is_empty());
    assert_eq!(projection.tab_counts, BoardTabCounts::default());
    assert_eq!(projection.total_count, 0);
    assert_eq!(projection.project_id, meta().project_id);
    assert_eq!(projection.revision, 9);
    assert_eq!(projection.as_of_seq, 12);
}
