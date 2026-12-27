//! P3-03 board contract tests: fixture round-trip, counts/cards invariant, strict query
//! validation and core/wire tab alignment.

use atrium_contracts::board::{
    BoardQuery, BoardSnapshotView, BoardTab, BoardTabCounts, MAX_BOARD_SEARCH_CHARS,
};
use atrium_contracts::domain::{TaskKind, TaskStatus};
use atrium_contracts::ids::{ProjectId, TaskId};
use atrium_contracts::validation::{Validate, ValidationLocation};
use serde_json::Value;

const PROJECT_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00";

#[test]
fn board_snapshot_fixture_round_trips_and_counts_match_cards() {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/board_snapshot.json")).expect("fixture JSON");
    let snapshot: BoardSnapshotView =
        serde_json::from_value(fixture.clone()).expect("fixture deserializes");
    assert_eq!(snapshot.project_id, ProjectId::parse(PROJECT_ID).unwrap());
    assert_eq!(snapshot.revision, snapshot.as_of_seq);
    assert!(snapshot.counts.is_consistent());
    assert_eq!(snapshot.counts.total, snapshot.total_count);
    assert_eq!(snapshot.counts.total, 3);

    for tab in BoardTab::ALL {
        let rendered = snapshot.items.iter().filter(|card| card.tab == tab).count();
        assert_eq!(
            u32::try_from(rendered).unwrap(),
            snapshot.counts.count(tab),
            "counts must equal rendered top-level cards for {tab:?}"
        );
        if tab == BoardTab::Cancelled {
            assert_eq!(snapshot.counts.cancelled, 0);
        }
    }
    assert_eq!(snapshot.items.len(), snapshot.total_count as usize);

    let goal = &snapshot.items[0];
    assert!(goal.is_goal);
    assert!(goal.expanded);
    assert_eq!(goal.child_count, 3);
    assert_eq!(goal.children.len(), 3);
    assert_eq!(goal.children[0].status, TaskStatus::Running);
    assert!(!goal.children[0].needs_attention);
    assert_eq!(goal.children[1].status, TaskStatus::Blocked);
    assert_eq!(goal.pending_dependency_count, 0);
    assert_eq!(goal.children[1].pending_dependency_count, 1);
    assert_eq!(snapshot.items[1].pending_dependency_count, 2);
    assert!(goal.children[1].needs_attention);
    assert_eq!(
        goal.children[1].needs_attention_reason.as_deref(),
        Some("Retry budget exhausted.")
    );
    assert_eq!(goal.children[2].kind, TaskKind::Audit);
    let child_id = TaskId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e41").unwrap();
    assert!(
        snapshot.items.iter().all(|card| card.id != child_id),
        "children never appear as independent top-level cards"
    );

    assert_eq!(serde_json::to_value(&snapshot).unwrap(), fixture);
}

#[test]
fn older_snapshots_without_prerequisite_counts_are_still_readable() {
    let mut fixture: Value =
        serde_json::from_str(include_str!("fixtures/board_snapshot.json")).unwrap();
    fixture["items"][1]
        .as_object_mut()
        .unwrap()
        .remove("pending_dependency_count");
    fixture["items"][0]["children"][1]
        .as_object_mut()
        .unwrap()
        .remove("pending_dependency_count");
    let snapshot: BoardSnapshotView = serde_json::from_value(fixture).unwrap();
    assert_eq!(snapshot.items[1].pending_dependency_count, 0);
    assert_eq!(snapshot.items[0].children[1].pending_dependency_count, 0);
}

#[test]
fn board_query_defaults_strict_unknown_fields_and_validation() {
    let default: BoardQuery = serde_json::from_value(serde_json::json!({})).unwrap();
    assert_eq!(default, BoardQuery::default());
    assert!(!default.include_cancelled);
    assert!(default.validate().is_ok());

    let unknown = serde_json::json!({"bogus": true});
    assert!(serde_json::from_value::<BoardQuery>(unknown).is_err());

    let parsed = serde_json::from_value::<BoardQuery>(serde_json::json!({
        "tab": "in_progress",
        "status": ["ready", "blocked"],
        "kind": ["audit"],
        "priority": 4,
        "q": "  Checkout  ",
        "expanded": ["0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e40"],
        "include_cancelled": true,
        "limit": 25,
        "cursor": "abc"
    }))
    .unwrap();
    assert_eq!(parsed.tab, Some(BoardTab::InProgress));
    assert_eq!(parsed.status, vec![TaskStatus::Ready, TaskStatus::Blocked]);
    assert_eq!(parsed.kind, vec![TaskKind::Audit]);
    assert_eq!(parsed.priority, Some(4));
    assert!(parsed.include_cancelled);
    assert_eq!(parsed.expanded.len(), 1);
    assert!(parsed.validate().is_ok());

    for (query, path) in [
        (
            BoardQuery {
                limit: Some(0),
                ..BoardQuery::default()
            },
            "/limit",
        ),
        (
            BoardQuery {
                limit: Some(201),
                ..BoardQuery::default()
            },
            "/limit",
        ),
        (
            BoardQuery {
                priority: Some(1_000_001),
                ..BoardQuery::default()
            },
            "/priority",
        ),
        (
            BoardQuery {
                q: Some(" ".repeat(3) + &"a".repeat(MAX_BOARD_SEARCH_CHARS + 1)),
                ..BoardQuery::default()
            },
            "/q",
        ),
        (
            BoardQuery {
                q: Some("a".repeat(MAX_BOARD_SEARCH_CHARS + 1)),
                ..BoardQuery::default()
            },
            "/q",
        ),
    ] {
        let issues = query.validate().expect_err("invalid query");
        assert!(issues.iter().any(|issue| issue.path == path), "{issues:?}");
        assert!(issues.iter().all(|issue| issue.path != "/cursor"));
    }

    let trimmed_ok = BoardQuery {
        q: Some(" ".repeat(10) + &"a".repeat(MAX_BOARD_SEARCH_CHARS) + " "),
        ..BoardQuery::default()
    };
    assert!(trimmed_ok.validate().is_ok());

    let limit_issue = BoardQuery {
        limit: Some(0),
        ..BoardQuery::default()
    }
    .validate()
    .unwrap_err();
    assert_eq!(limit_issue[0].code, "out_of_range");
    assert_eq!(limit_issue[0].location, ValidationLocation::Body);
}

#[test]
fn board_tabs_align_with_core_and_counts_consistency() {
    assert_eq!(BoardTab::DEFAULT_TABS.len(), 5);
    assert_eq!(
        &BoardTab::DEFAULT_TABS[..2],
        &[BoardTab::Backlog, BoardTab::Queued]
    );
    assert_eq!(BoardTab::ALL.len(), 6);
    for tab in BoardTab::ALL {
        let core: atrium_core::board::BoardTab = tab.into();
        assert_eq!(core.as_str(), tab.as_str());
        assert_eq!(BoardTab::from(core), tab);
        assert_eq!(BoardTab::from(core).is_default(), core.is_default());
    }
    let counts = BoardTabCounts {
        backlog: 6,
        queued: 1,
        in_progress: 2,
        failed: 3,
        done: 4,
        cancelled: 5,
        total: 21,
    };
    assert!(counts.is_consistent());
    assert_eq!(counts.count(BoardTab::Backlog), 6);
    assert_eq!(counts.count(BoardTab::InProgress), 2);
    let inconsistent = BoardTabCounts {
        total: 14,
        ..counts
    };
    assert!(!inconsistent.is_consistent());

    let schema = serde_json::to_value(schemars::schema_for!(BoardSnapshotView)).unwrap();
    assert!(schema["properties"].get("counts").is_some());
    assert!(schema["properties"].get("items").is_some());
    let query_schema = serde_json::to_value(schemars::schema_for!(BoardQuery)).unwrap();
    assert_eq!(query_schema["additionalProperties"], false);
}
