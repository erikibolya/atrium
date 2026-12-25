//! P3-06 pure/unit tests: core `TaskKind::Audit` read-only completion rules regression and
//! audit-task service/hook pure classification invariants.

use atrium_core::{
    FailureClass, FailureReason, MergePolicy, RunFailureClassifier, TaskKind, TaskStateMachine,
    TaskStatus, TaskTransitionError,
};

#[test]
fn audit_task_completes_read_only_from_running_to_done_without_review() {
    assert!(TaskKind::Audit.is_read_only());
    assert!(!TaskKind::Audit.requires_review());
    assert!(!TaskKind::Audit.automerge_permitted());
    assert!(TaskStateMachine::can_transition(
        TaskStatus::Running,
        TaskStatus::Done,
        TaskKind::Audit
    ));
    assert_eq!(
        TaskStateMachine::complete_audit(TaskStatus::Running, TaskKind::Audit),
        Ok(TaskStatus::Done)
    );
    assert_eq!(
        TaskStateMachine::transition(TaskStatus::Running, TaskStatus::Done, TaskKind::Audit),
        Ok(TaskStatus::Done)
    );

    // Audit can never enter Review or leave it, even through the generic transition helper.
    for from in [
        TaskStatus::Backlog,
        TaskStatus::Ready,
        TaskStatus::Running,
        TaskStatus::Review,
        TaskStatus::Done,
        TaskStatus::Blocked,
        TaskStatus::Cancelled,
    ] {
        assert!(
            !TaskStateMachine::can_transition(from, TaskStatus::Review, TaskKind::Audit),
            "audit must never transition {from} -> review"
        );
        if from == TaskStatus::Review {
            for to in [
                TaskStatus::Backlog,
                TaskStatus::Ready,
                TaskStatus::Running,
                TaskStatus::Done,
                TaskStatus::Blocked,
                TaskStatus::Cancelled,
            ] {
                assert!(
                    !TaskStateMachine::can_transition(from, to, TaskKind::Audit),
                    "audit must never transition out of review to {to}"
                );
            }
        }
    }
    assert!(!TaskStateMachine::can_transition(
        TaskStatus::Running,
        TaskStatus::Done,
        TaskKind::Implementation
    ));
    assert!(matches!(
        TaskStateMachine::complete_audit(TaskStatus::Ready, TaskKind::Audit),
        Err(TaskTransitionError::AuditCompletionRequiresRunning {
            from: TaskStatus::Ready
        })
    ));
    assert!(matches!(
        TaskStateMachine::complete_audit(TaskStatus::Running, TaskKind::Implementation),
        Err(TaskTransitionError::InvalidTransition { .. })
    ));
    assert!(matches!(
        TaskStateMachine::complete_audit(TaskStatus::Running, TaskKind::DesignStudy),
        Err(TaskTransitionError::InvalidTransition { .. })
    ));
    assert!(matches!(
        TaskStateMachine::complete_audit(TaskStatus::Running, TaskKind::VisualTask),
        Err(TaskTransitionError::InvalidTransition { .. })
    ));
    // Audit still allows ordinary non-review transitions (failure/queue/cancel paths).
    assert!(TaskStateMachine::can_transition(
        TaskStatus::Running,
        TaskStatus::Ready,
        TaskKind::Audit
    ));
    assert!(TaskStateMachine::can_transition(
        TaskStatus::Running,
        TaskStatus::Blocked,
        TaskKind::Audit
    ));
    assert!(TaskStateMachine::can_transition(
        TaskStatus::Running,
        TaskStatus::Cancelled,
        TaskKind::Audit
    ));
    assert!(TaskStateMachine::can_transition(
        TaskStatus::Review,
        TaskStatus::Done,
        TaskKind::Implementation
    ));
}

#[test]
fn audit_never_automerge_even_with_full_autonomy_verify_and_review() {
    for policy in [MergePolicy::HumanApproval, MergePolicy::FullAutonomy] {
        assert!(!TaskStateMachine::automerge_allowed(
            TaskKind::Audit,
            policy,
            true,
            true
        ));
        assert!(!TaskStateMachine::can_automerge(TaskKind::Audit));
    }
    assert!(TaskStateMachine::automerge_allowed(
        TaskKind::Implementation,
        MergePolicy::FullAutonomy,
        true,
        true
    ));
    assert!(TaskStateMachine::requires_review(TaskKind::Implementation));
    assert!(TaskStateMachine::requires_review(TaskKind::DesignStudy));
    assert!(TaskStateMachine::requires_review(TaskKind::VisualTask));
    assert!(!TaskStateMachine::requires_review(TaskKind::Audit));
}

#[test]
fn audit_report_failure_shared_classifier_policy() {
    // Malformed/empty/oversized report is a configuration failure: shared classifier marks it
    // configuration (not infrastructure); the server configuration-block path refunds the claimed
    // agent attempt and blocks for attention (tested against real Postgres in p3_06_db).
    assert_eq!(
        FailureReason::AuditReportInvalid.class(),
        FailureClass::Configuration
    );
    assert!(
        RunFailureClassifier::classify(FailureReason::AuditReportInvalid, None).is_configuration()
    );
    assert!(
        !RunFailureClassifier::classify(FailureReason::AuditReportInvalid, None)
            .is_infrastructure()
    );
    assert!(
        !RunFailureClassifier::classify(FailureReason::AuditReportInvalid, None)
            .counts_toward_failure_streak()
    );
    assert!(
        !RunFailureClassifier::classify(FailureReason::AuditReportInvalid, None)
            .consumes_agent_attempt()
    );

    // Audit worktree mutation is task-attributable: consumes an attempt and follows the feedback
    // gate (retry until budget then block), never silently succeeds.
    assert_eq!(
        FailureReason::VerifyDirtyTree.class(),
        FailureClass::TaskAttributable
    );
    assert!(
        RunFailureClassifier::classify(FailureReason::VerifyDirtyTree, None).is_task_attributable()
    );
    assert!(
        RunFailureClassifier::classify(FailureReason::VerifyDirtyTree, None)
            .consumes_agent_attempt()
    );

    // Infrastructure-shaped failures never consume a task attempt.
    for reason in [
        FailureReason::OpencodeOffline,
        FailureReason::Timeout,
        FailureReason::WorkerOffline,
        FailureReason::LeaseLost,
        FailureReason::WorktreeFailed,
    ] {
        let class = RunFailureClassifier::classify(reason, None);
        assert!(class.is_infrastructure(), "{reason} must be infrastructure");
        assert!(!class.consumes_agent_attempt());
        assert!(!class.counts_toward_failure_streak());
    }
}
