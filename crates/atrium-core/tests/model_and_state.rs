//! Pure unit tests for `atrium-core` (model and state).

use std::str::FromStr;

use atrium_core::{
    MergePolicy, ProjectId, RunId, RunStateMachine, RunStatus, RunTransitionError, TaskId,
    TaskKind, TaskStateMachine, TaskStatus, TaskTransitionError,
};
use uuid::Uuid;

const ALL_TASK_STATUSES: [TaskStatus; 7] = [
    TaskStatus::Backlog,
    TaskStatus::Ready,
    TaskStatus::Running,
    TaskStatus::Review,
    TaskStatus::Done,
    TaskStatus::Blocked,
    TaskStatus::Cancelled,
];

const ALL_TASK_KINDS: [TaskKind; 4] = [
    TaskKind::Implementation,
    TaskKind::DesignStudy,
    TaskKind::Audit,
    TaskKind::VisualTask,
];

const ALL_RUN_STATUSES: [RunStatus; 6] = [
    RunStatus::Starting,
    RunStatus::Running,
    RunStatus::WaitingForApproval,
    RunStatus::Succeeded,
    RunStatus::Failed,
    RunStatus::Cancelled,
];

#[test]
fn task_status_wire_names_round_trip() {
    let expected = [
        (TaskStatus::Backlog, "backlog"),
        (TaskStatus::Ready, "ready"),
        (TaskStatus::Running, "running"),
        (TaskStatus::Review, "review"),
        (TaskStatus::Done, "done"),
        (TaskStatus::Blocked, "blocked"),
        (TaskStatus::Cancelled, "cancelled"),
    ];
    for (status, name) in expected {
        assert_eq!(status.as_str(), name);
        assert_eq!(status.to_string(), name);
        let json = serde_json::to_string(&status).expect("serialize status");
        assert_eq!(json, format!("\"{name}\""));
        let back: TaskStatus = serde_json::from_str(&json).expect("deserialize status");
        assert_eq!(back, status);
    }
}

#[test]
fn task_kind_wire_names_and_gate_predicates() {
    let expected = [
        (
            TaskKind::Implementation,
            "implementation",
            true,
            true,
            false,
        ),
        (TaskKind::DesignStudy, "design_study", false, true, false),
        (TaskKind::Audit, "audit", false, false, true),
        (TaskKind::VisualTask, "visual_task", true, true, false),
    ];
    for (kind, name, automerge, requires_review, read_only) in expected {
        assert_eq!(kind.as_str(), name);
        assert_eq!(kind.to_string(), name);
        assert_eq!(kind.automerge_permitted(), automerge);
        assert_eq!(kind.requires_review(), requires_review);
        assert_eq!(kind.is_read_only(), read_only);
        let json = serde_json::to_string(&kind).expect("serialize kind");
        assert_eq!(json, format!("\"{name}\""));
        let back: TaskKind = serde_json::from_str(&json).expect("deserialize kind");
        assert_eq!(back, kind);
    }
}

#[test]
fn run_status_wire_names_and_predicates() {
    let expected = [
        (RunStatus::Starting, "starting", false, true),
        (RunStatus::Running, "running", false, true),
        (
            RunStatus::WaitingForApproval,
            "waiting_for_approval",
            false,
            true,
        ),
        (RunStatus::Succeeded, "succeeded", true, false),
        (RunStatus::Failed, "failed", true, false),
        (RunStatus::Cancelled, "cancelled", true, false),
    ];
    for (status, name, terminal, active) in expected {
        assert_eq!(status.as_str(), name);
        assert_eq!(status.to_string(), name);
        assert_eq!(status.is_terminal(), terminal);
        assert_eq!(status.is_active(), active);
        let json = serde_json::to_string(&status).expect("serialize run status");
        assert_eq!(json, format!("\"{name}\""));
        let back: RunStatus = serde_json::from_str(&json).expect("deserialize run status");
        assert_eq!(back, status);
    }
}

#[test]
fn task_status_closed_and_terminal_predicates() {
    for status in ALL_TASK_STATUSES {
        let closed = matches!(status, TaskStatus::Done | TaskStatus::Cancelled);
        assert_eq!(status.is_closed(), closed);
        assert_eq!(status.is_open(), !closed);
        assert_eq!(status.is_terminal(), closed);
    }
}

#[test]
fn base_task_transition_table_is_exact() {
    use TaskStatus::{Backlog, Blocked, Cancelled, Done, Ready, Review, Running};

    let expected = [
        (Backlog, vec![Ready, Cancelled]),
        (Ready, vec![Running, Backlog, Blocked, Cancelled]),
        (Running, vec![Review, Ready, Blocked, Cancelled]),
        (Review, vec![Done, Ready, Blocked, Cancelled]),
        (Blocked, vec![Ready, Cancelled]),
        (Done, vec![]),
        (Cancelled, vec![]),
    ];

    for from in ALL_TASK_STATUSES {
        let allowed = from.allowed_transitions();
        let expected_row = expected
            .iter()
            .find(|(status, _)| *status == from)
            .map(|(_, row)| row.clone())
            .expect("every status has an expected row");
        assert_eq!(allowed, expected_row.as_slice());
        for to in ALL_TASK_STATUSES {
            assert_eq!(
                from.can_transition_to(to),
                expected_row.contains(&to),
                "transition {from} -> {to}"
            );
            assert!(!from.can_transition_to(from), "self transition {from}");
        }
    }
}

#[test]
fn implementation_and_visual_tasks_follow_base_table_plus_review_gate() {
    for kind in [
        TaskKind::Implementation,
        TaskKind::VisualTask,
        TaskKind::DesignStudy,
    ] {
        for from in ALL_TASK_STATUSES {
            for to in ALL_TASK_STATUSES {
                assert_eq!(
                    TaskStateMachine::can_transition(from, to, kind),
                    from.can_transition_to(to),
                    "{kind}: {from} -> {to}"
                );
            }
        }
        assert!(!TaskStateMachine::can_transition(
            TaskStatus::Running,
            TaskStatus::Done,
            kind
        ));
        assert!(TaskStateMachine::requires_review(kind));
    }
}

#[test]
fn audit_task_completes_directly_from_running_and_never_enters_review() {
    assert!(TaskStateMachine::can_transition(
        TaskStatus::Running,
        TaskStatus::Done,
        TaskKind::Audit
    ));
    assert!(!TaskStateMachine::can_transition(
        TaskStatus::Running,
        TaskStatus::Review,
        TaskKind::Audit
    ));
    assert_eq!(
        TaskStateMachine::transition(TaskStatus::Running, TaskStatus::Done, TaskKind::Audit),
        Ok(TaskStatus::Done)
    );
    assert_eq!(
        TaskStateMachine::complete_audit(TaskStatus::Running, TaskKind::Audit),
        Ok(TaskStatus::Done)
    );
    assert!(!TaskStateMachine::requires_review(TaskKind::Audit));

    for from in [
        TaskStatus::Backlog,
        TaskStatus::Ready,
        TaskStatus::Review,
        TaskStatus::Blocked,
    ] {
        assert!(!TaskStateMachine::can_transition(
            from,
            TaskStatus::Done,
            TaskKind::Audit
        ));
        assert_eq!(
            TaskStateMachine::complete_audit(from, TaskKind::Audit),
            Err(TaskTransitionError::AuditCompletionRequiresRunning { from })
        );
    }
    for kind in [
        TaskKind::Implementation,
        TaskKind::DesignStudy,
        TaskKind::VisualTask,
    ] {
        assert_eq!(
            TaskStateMachine::complete_audit(TaskStatus::Running, kind),
            Err(TaskTransitionError::InvalidTransition {
                from: TaskStatus::Running,
                to: TaskStatus::Done,
                kind,
            })
        );
    }
}

#[test]
fn an_unconfirmed_merge_can_only_quarantine_a_review_and_cannot_open_an_audit_review() {
    for kind in ALL_TASK_KINDS {
        for from in ALL_TASK_STATUSES {
            let result = TaskStateMachine::block_unconfirmed_merge(from, kind);
            if from == TaskStatus::Review {
                assert_eq!(result, Ok(TaskStatus::Blocked));
            } else {
                assert_eq!(
                    result,
                    Err(TaskTransitionError::InvalidTransition {
                        from,
                        to: TaskStatus::Blocked,
                        kind,
                    })
                );
            }
            assert!(!TaskStateMachine::can_transition(
                from,
                TaskStatus::Review,
                TaskKind::Audit
            ));
            assert!(!TaskStateMachine::can_transition(
                TaskStatus::Review,
                from,
                TaskKind::Audit
            ));
        }
    }
}

#[test]
fn task_transition_errors_are_typed_and_clear() {
    let error = TaskStateMachine::transition(
        TaskStatus::Done,
        TaskStatus::Ready,
        TaskKind::Implementation,
    )
    .expect_err("done is terminal");
    assert_eq!(
        error,
        TaskTransitionError::InvalidTransition {
            from: TaskStatus::Done,
            to: TaskStatus::Ready,
            kind: TaskKind::Implementation,
        }
    );
    assert_eq!(
        error.to_string(),
        "task transition done -> ready is not allowed for kind implementation"
    );

    let audit_error = TaskStateMachine::complete_audit(TaskStatus::Ready, TaskKind::Audit)
        .expect_err("audit must be running");
    assert_eq!(
        audit_error.to_string(),
        "an audit task can complete only from running, not ready"
    );
}

#[test]
fn design_study_never_automerge_and_visual_proof_never_bypasses_gates() {
    assert!(!TaskStateMachine::can_automerge(TaskKind::DesignStudy));
    assert!(!TaskStateMachine::can_automerge(TaskKind::Audit));
    assert!(TaskStateMachine::can_automerge(TaskKind::Implementation));
    assert!(TaskStateMachine::can_automerge(TaskKind::VisualTask));

    for kind in ALL_TASK_KINDS {
        let permitted = matches!(kind, TaskKind::Implementation | TaskKind::VisualTask);
        for policy in [MergePolicy::HumanApproval, MergePolicy::FullAutonomy] {
            for verify_passed in [false, true] {
                for review_approved in [false, true] {
                    let expected = permitted
                        && policy == MergePolicy::FullAutonomy
                        && verify_passed
                        && review_approved;
                    assert_eq!(
                        TaskStateMachine::automerge_allowed(
                            kind,
                            policy,
                            verify_passed,
                            review_approved
                        ),
                        expected,
                        "{kind} {policy:?} verify={verify_passed} review={review_approved}"
                    );
                }
            }
        }
    }

    assert!(!TaskStateMachine::automerge_allowed(
        TaskKind::DesignStudy,
        MergePolicy::FullAutonomy,
        true,
        true
    ));
    assert!(!TaskStateMachine::automerge_allowed(
        TaskKind::VisualTask,
        MergePolicy::FullAutonomy,
        false,
        true
    ));
    assert!(!TaskStateMachine::automerge_allowed(
        TaskKind::Implementation,
        MergePolicy::HumanApproval,
        true,
        true
    ));
}

#[test]
fn merge_policy_wire_names_round_trip() {
    for (policy, name) in [
        (MergePolicy::HumanApproval, "human_approval"),
        (MergePolicy::FullAutonomy, "full_autonomy"),
    ] {
        let json = serde_json::to_string(&policy).expect("serialize merge policy");
        assert_eq!(json, format!("\"{name}\""));
        let back: MergePolicy = serde_json::from_str(&json).expect("deserialize merge policy");
        assert_eq!(back, policy);
    }
}

#[test]
fn run_transition_table_is_exact_and_terminal_states_stick() {
    use RunStatus::{Cancelled, Failed, Running, Starting, Succeeded, WaitingForApproval};

    let expected = [
        (Starting, vec![Running, Failed, Cancelled]),
        (
            Running,
            vec![WaitingForApproval, Succeeded, Failed, Cancelled],
        ),
        (WaitingForApproval, vec![Running, Failed, Cancelled]),
        (Succeeded, vec![]),
        (Failed, vec![]),
        (Cancelled, vec![]),
    ];

    for from in ALL_RUN_STATUSES {
        let expected_row = expected
            .iter()
            .find(|(status, _)| *status == from)
            .map(|(_, row)| row.clone())
            .expect("every run status has an expected row");
        assert_eq!(from.allowed_transitions(), expected_row.as_slice());
        for to in ALL_RUN_STATUSES {
            let allowed = expected_row.contains(&to);
            assert_eq!(RunStateMachine::can_transition(from, to), allowed);
            if allowed {
                assert_eq!(RunStateMachine::transition(from, to), Ok(to));
            } else {
                assert_eq!(
                    RunStateMachine::transition(from, to),
                    Err(RunTransitionError::InvalidTransition { from, to })
                );
            }
        }
        assert_eq!(RunStateMachine::is_terminal(from), from.is_terminal());
    }
}

#[test]
fn failed_run_is_terminal_and_retries_are_new_attempts() {
    for terminal in [
        RunStatus::Succeeded,
        RunStatus::Failed,
        RunStatus::Cancelled,
    ] {
        assert_eq!(terminal.allowed_transitions(), &[]);
        assert_eq!(
            RunStateMachine::transition(terminal, RunStatus::Starting),
            Err(RunTransitionError::InvalidTransition {
                from: terminal,
                to: RunStatus::Starting,
            })
        );
    }
    let error = RunTransitionError::InvalidTransition {
        from: RunStatus::Succeeded,
        to: RunStatus::Running,
    };
    assert_eq!(
        error.to_string(),
        "run transition succeeded -> running is not allowed"
    );
}

#[test]
fn typed_ids_are_transparent_uuids_with_display_and_parse() {
    let raw = Uuid::from_u128(0x0193_b7a2_5c1e_7f30_9a44_2b8f_1c6d_9e01);
    let project = ProjectId::new(raw);
    let task = TaskId::from(raw);
    let run: RunId = raw.into();

    assert_eq!(project.as_uuid(), raw);
    assert_eq!(Uuid::from(task), raw);
    assert_eq!(run.as_uuid(), raw);
    assert_eq!(project.to_string(), raw.to_string());
    assert_eq!(
        ProjectId::from_str(&project.to_string()).expect("parse project id"),
        project
    );
    assert_eq!(
        TaskId::from_str(&task.to_string()).expect("parse task id"),
        task
    );
    assert_eq!(
        RunId::from_str(&run.to_string()).expect("parse run id"),
        run
    );
    assert!(ProjectId::from_str("not-a-uuid").is_err());

    let json = serde_json::to_string(&task).expect("serialize task id");
    assert_eq!(json, format!("\"{raw}\""));
    let back: TaskId = serde_json::from_str(&json).expect("deserialize task id");
    assert_eq!(back, task);

    let mut ids = [
        ProjectId::new(Uuid::from_u128(3)),
        ProjectId::new(Uuid::from_u128(1)),
        ProjectId::new(Uuid::from_u128(2)),
    ];
    ids.sort();
    assert_eq!(ids[0].as_uuid(), Uuid::from_u128(1));
    assert_eq!(ids[2].as_uuid(), Uuid::from_u128(3));
}
