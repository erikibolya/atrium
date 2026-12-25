//! Pure unit tests for `atrium-core` (goal).

use atrium_core::{ParentGoalStatusRule, TaskStatus};

const ALL_STATUSES: [TaskStatus; 7] = [
    TaskStatus::Backlog,
    TaskStatus::Ready,
    TaskStatus::Running,
    TaskStatus::Review,
    TaskStatus::Done,
    TaskStatus::Blocked,
    TaskStatus::Cancelled,
];

const OPEN_STATUSES: [TaskStatus; 5] = [
    TaskStatus::Backlog,
    TaskStatus::Ready,
    TaskStatus::Running,
    TaskStatus::Review,
    TaskStatus::Blocked,
];

#[test]
fn rule_classifies_only_done_and_cancelled_as_closed() {
    for status in ALL_STATUSES {
        let closed = matches!(status, TaskStatus::Done | TaskStatus::Cancelled);
        assert_eq!(ParentGoalStatusRule::is_closed(status), closed);
        assert_eq!(ParentGoalStatusRule::is_open(status), !closed);
    }
}

#[test]
fn no_children_means_not_a_goal_and_status_is_unchanged() {
    assert_eq!(ParentGoalStatusRule::derive(&[]), None);
    for status in ALL_STATUSES {
        assert_eq!(ParentGoalStatusRule::next(status, &[]), None);
    }
}

#[test]
fn any_open_child_keeps_the_goal_open() {
    for open in OPEN_STATUSES {
        assert_eq!(
            ParentGoalStatusRule::derive(&[TaskStatus::Done, open]),
            Some(TaskStatus::Backlog)
        );
        assert_eq!(
            ParentGoalStatusRule::derive(&[TaskStatus::Cancelled, open]),
            Some(TaskStatus::Backlog)
        );
    }
}

#[test]
fn all_closed_children_require_goal_evidence() {
    let closed_combinations = [
        vec![TaskStatus::Done],
        vec![TaskStatus::Done, TaskStatus::Done],
        vec![TaskStatus::Cancelled, TaskStatus::Cancelled],
        vec![TaskStatus::Done, TaskStatus::Cancelled],
        vec![
            TaskStatus::Cancelled,
            TaskStatus::Done,
            TaskStatus::Cancelled,
        ],
    ];
    for children in closed_combinations {
        assert_eq!(
            ParentGoalStatusRule::derive(&children),
            Some(TaskStatus::Blocked)
        );
        assert_eq!(
            ParentGoalStatusRule::projection(TaskStatus::Done, &children),
            TaskStatus::Done
        );
        assert_eq!(
            ParentGoalStatusRule::next(TaskStatus::Blocked, &children),
            None
        );
    }
}

#[test]
fn next_reopens_a_done_goal_while_any_child_is_open() {
    for open in OPEN_STATUSES {
        assert_eq!(
            ParentGoalStatusRule::next(TaskStatus::Done, &[open]),
            Some(TaskStatus::Backlog)
        );
        assert_eq!(
            ParentGoalStatusRule::next(TaskStatus::Done, &[TaskStatus::Done, open]),
            Some(TaskStatus::Backlog)
        );
    }
}

#[test]
fn next_requests_acceptance_when_all_children_close() {
    for current in [
        TaskStatus::Backlog,
        TaskStatus::Ready,
        TaskStatus::Running,
        TaskStatus::Review,
    ] {
        assert_eq!(
            ParentGoalStatusRule::next(current, &[TaskStatus::Done]),
            Some(TaskStatus::Blocked)
        );
        assert_eq!(
            ParentGoalStatusRule::next(current, &[TaskStatus::Cancelled]),
            Some(TaskStatus::Blocked)
        );
        assert_eq!(
            ParentGoalStatusRule::next(current, &[TaskStatus::Done, TaskStatus::Cancelled]),
            Some(TaskStatus::Blocked)
        );
    }
}

#[test]
fn next_leaves_consistent_and_cancelled_goals_alone() {
    for open in OPEN_STATUSES {
        for current in [
            TaskStatus::Backlog,
            TaskStatus::Ready,
            TaskStatus::Running,
            TaskStatus::Review,
            TaskStatus::Blocked,
        ] {
            assert_eq!(
                ParentGoalStatusRule::next(current, &[open]),
                None,
                "{current} with open child {open} is already open"
            );
        }
        assert_eq!(
            ParentGoalStatusRule::next(TaskStatus::Cancelled, &[open]),
            None,
            "a cancelled goal is never reopened"
        );
    }
    assert_eq!(
        ParentGoalStatusRule::next(TaskStatus::Done, &[TaskStatus::Done]),
        None
    );
    assert_eq!(
        ParentGoalStatusRule::next(
            TaskStatus::Cancelled,
            &[TaskStatus::Done, TaskStatus::Cancelled]
        ),
        None
    );
}

#[test]
fn exhaustive_child_status_combinations_preserve_goal_invariants() {
    let mut combinations: Vec<Vec<TaskStatus>> = Vec::new();
    for first in ALL_STATUSES {
        combinations.push(vec![first]);
        for second in ALL_STATUSES {
            combinations.push(vec![first, second]);
        }
    }

    for children in combinations {
        let all_closed = children
            .iter()
            .all(|status| ParentGoalStatusRule::is_closed(*status));
        let derived = ParentGoalStatusRule::derive(&children).expect("non-empty children");
        if all_closed {
            assert_eq!(derived, TaskStatus::Blocked);
        } else {
            assert_eq!(derived, TaskStatus::Backlog);
            assert_ne!(derived, TaskStatus::Done);
        }

        for current in ALL_STATUSES {
            let next = ParentGoalStatusRule::next(current, &children);
            match next {
                Some(next_status) => {
                    assert_ne!(next_status, current);
                    assert_eq!(next_status, derived);
                    assert_ne!(next_status, TaskStatus::Cancelled);
                }
                None => {
                    if all_closed {
                        assert!(
                            matches!(
                                current,
                                TaskStatus::Done | TaskStatus::Cancelled | TaskStatus::Blocked
                            ),
                            "closed children preserve terminal goals and prior blocks"
                        );
                    } else {
                        assert_ne!(
                            current,
                            TaskStatus::Done,
                            "open child must never leave goal done"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn next_is_deterministic_and_idempotent() {
    for current in ALL_STATUSES {
        for open in OPEN_STATUSES {
            let children = [TaskStatus::Done, open];
            let first = ParentGoalStatusRule::next(current, &children);
            let second = ParentGoalStatusRule::next(current, &children);
            assert_eq!(first, second);

            if let Some(corrected) = first {
                assert_eq!(
                    ParentGoalStatusRule::next(corrected, &children),
                    None,
                    "applying the correction again must be a no-op"
                );
            }
        }
    }
}
