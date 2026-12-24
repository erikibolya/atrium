//! P3-02 pure core rule tests: split planning/validation, retry guidance, unblock planning and
//! the review/attempt gate regression matrix.

#![allow(clippy::too_many_lines)]

use atrium_core::split::{
    MAX_RETRY_GUIDANCE_CHARS, MAX_SPLIT_CHILDREN, MAX_SPLIT_DEPTH, MAX_SPLIT_TEXT_CHARS,
    MAX_TASK_MAX_ATTEMPTS, MAX_UNBLOCK_EXTRA_ATTEMPTS, SplitChildDraft, SplitError, SplitFinding,
    SplitLimits, SplitPlanInput, SplitTaskNode, UnblockInput, drafts_from_findings, plan_split,
    plan_unblock, validate_retry_guidance,
};
use atrium_core::{
    AttemptBudget, BlockReason, FailureClass, FailureReason, ParentGoalStatusRule,
    RepeatedFailureGate, ReviewEvidence, ReviewFeedbackAction, ReviewFeedbackHistory,
    ReviewFeedbackInput, ReviewFeedbackLimits, ReviewFeedbackPolicy, ReviewFeedbackReason,
    ReviewFeedbackSignature, ReviewFinding, ReviewFindingSeverity, ReviewVerdict,
    RunFailureClassifier, TaskKind, TaskStatus, classify_failure,
};
use uuid::Uuid;

fn tid(value: u128) -> atrium_core::TaskId {
    atrium_core::TaskId::new(Uuid::from_u128(value))
}

fn pid(value: u128) -> atrium_core::ProjectId {
    atrium_core::ProjectId::new(Uuid::from_u128(value))
}

fn node(
    id: u128,
    project: u128,
    parent: Option<u128>,
    kind: TaskKind,
    status: TaskStatus,
) -> SplitTaskNode {
    SplitTaskNode {
        id: tid(id),
        project_id: pid(project),
        parent_id: parent.map(tid),
        kind,
        status,
    }
}

fn blocked_parent() -> SplitTaskNode {
    node(1, 10, None, TaskKind::Implementation, TaskStatus::Blocked)
}

fn draft(key: Option<&str>, title: &str) -> SplitChildDraft {
    SplitChildDraft {
        key: key.map(str::to_owned),
        title: title.to_owned(),
        description: None,
        acceptance_criteria: None,
        kind: None,
        priority: None,
        parent_id: None,
        draft_id: None,
    }
}

fn base_input(drafts: Vec<SplitChildDraft>) -> SplitPlanInput {
    let parent = blocked_parent();
    SplitPlanInput {
        existing_tasks: vec![parent.clone()],
        parent,
        parent_priority: 4,
        drafts,
        limits: SplitLimits::default(),
    }
}

#[test]
fn split_plan_sorts_keys_inherits_fields_and_redacts_text() {
    let parent = blocked_parent();
    let mut first = draft(Some("Z-Fix"), "Fix footer password=TEST_split_title_secret");
    first.description = Some("Uses atr_pat_TEST_split_description_0123456789abcdefghij".to_owned());
    first.acceptance_criteria = Some("Footer no longer overlaps".to_owned());
    first.priority = Some(9);
    let mut second = draft(Some("a-tests"), "Add regression tests");
    second.kind = Some(TaskKind::VisualTask);
    let input = SplitPlanInput {
        existing_tasks: vec![parent.clone()],
        parent,
        parent_priority: 4,
        drafts: vec![first, second],
        limits: SplitLimits::default(),
    };
    let plan = plan_split(&input).expect("valid split plan");
    assert_eq!(plan.parent_task_id, tid(1));
    assert_eq!(plan.project_id, pid(10));
    assert_eq!(plan.parent_derived_status, TaskStatus::Backlog);
    assert_eq!(plan.parent_status_after, TaskStatus::Blocked);
    assert_eq!(plan.parent_status_correction, None);
    assert_eq!(plan.children.len(), 2);
    assert_eq!(plan.children[0].key, "a-tests");
    assert_eq!(plan.children[1].key, "z-fix");
    assert_eq!(plan.children[0].status, TaskStatus::Backlog);
    assert_eq!(plan.children[0].project_id, pid(10));
    assert_eq!(plan.children[0].parent_id, tid(1));
    assert_eq!(plan.children[0].kind, TaskKind::VisualTask);
    assert_eq!(plan.children[0].priority, 4);
    assert_eq!(plan.children[1].priority, 9);
    assert_eq!(plan.children[1].kind, TaskKind::Implementation);
    let title = &plan.children[1].title;
    assert!(title.contains("[REDACTED]"), "title: {title}");
    assert!(!title.contains("TEST_split_title_secret"));
    let description = plan.children[1]
        .description
        .as_deref()
        .expect("description");
    assert!(
        description.contains("[REDACTED]"),
        "description: {description}"
    );
    assert!(!description.contains("atr_pat_TEST_split_description"));
}

#[test]
fn split_plan_missing_keys_are_deterministic_and_reorder_independent() {
    let parent = blocked_parent();
    let make_input = |reverse: bool| {
        let mut drafts = vec![
            draft(None, "Add parser tests"),
            draft(None, "Fix parser guard"),
            draft(Some("explicit-key"), "Document behavior"),
        ];
        if reverse {
            drafts.reverse();
        }
        SplitPlanInput {
            existing_tasks: vec![parent.clone()],
            parent: parent.clone(),
            parent_priority: 0,
            drafts,
            limits: SplitLimits::default(),
        }
    };
    let forward = plan_split(&make_input(false)).expect("forward plan");
    let reversed = plan_split(&make_input(true)).expect("reversed plan");
    assert_eq!(forward, reversed);
    let keys: Vec<&str> = forward
        .children
        .iter()
        .map(|child| child.key.as_str())
        .collect();
    let mut sorted = keys.clone();
    sorted.sort_unstable();
    assert_eq!(keys, sorted);
    assert!(keys.iter().any(|key| key.starts_with("draft-")));
    assert!(keys.contains(&"explicit-key"));
    let mut duplicate_a = draft(Some("Fix-1"), "One");
    let mut duplicate_b = draft(Some("fix-1"), "Two");
    duplicate_a.draft_id = Some(tid(100));
    duplicate_b.draft_id = None;
    let error = plan_split(&base_input(vec![duplicate_a, duplicate_b])).expect_err("duplicate");
    assert_eq!(error, SplitError::DuplicateKey { index: 1 });
}

#[test]
fn split_plan_enforces_kind_status_and_parent_goal_rules() {
    let parent = blocked_parent();
    let design_parent = SplitTaskNode {
        kind: TaskKind::DesignStudy,
        ..parent.clone()
    };
    let mut input = base_input(vec![draft(Some("a"), "Child")]);
    input.parent = design_parent.clone();
    input.existing_tasks = vec![design_parent];
    assert_eq!(
        plan_split(&input),
        Err(SplitError::ParentKindIneligible {
            kind: TaskKind::DesignStudy
        })
    );

    for status in [TaskStatus::Running, TaskStatus::Done, TaskStatus::Cancelled] {
        let mut input = base_input(vec![draft(Some("a"), "Child")]);
        input.parent.status = status;
        input.existing_tasks = vec![input.parent.clone()];
        assert_eq!(
            plan_split(&input),
            Err(SplitError::ParentStatusIneligible { status })
        );
    }
    for status in [
        TaskStatus::Backlog,
        TaskStatus::Ready,
        TaskStatus::Review,
        TaskStatus::Blocked,
    ] {
        let mut input = base_input(vec![draft(Some("a"), "Child")]);
        input.parent.status = status;
        input.existing_tasks = vec![input.parent.clone()];
        let plan = plan_split(&input).expect("eligible parent status");
        assert_eq!(plan.parent_status_after, status);
        assert_eq!(plan.parent_derived_status, TaskStatus::Backlog);
        assert_eq!(plan.parent_status_correction, None);
    }

    let mut design_child = draft(Some("design"), "Design study");
    design_child.kind = Some(TaskKind::DesignStudy);
    assert_eq!(
        plan_split(&base_input(vec![design_child])),
        Err(SplitError::ChildKindIneligible {
            index: 0,
            kind: TaskKind::DesignStudy
        })
    );
    let mut audit_child = draft(Some("audit"), "Audit child");
    audit_child.kind = Some(TaskKind::Audit);
    assert!(plan_split(&base_input(vec![audit_child])).is_ok());

    // Existing closed children plus a new open child derive Backlog, matching goal.rs.
    let existing_done = node(2, 10, Some(1), TaskKind::Implementation, TaskStatus::Done);
    let mut input = base_input(vec![draft(Some("new"), "New remediation")]);
    input.existing_tasks = vec![parent.clone(), existing_done];
    let plan = plan_split(&input).expect("split with closed existing child");
    assert_eq!(plan.parent_derived_status, TaskStatus::Backlog);
    assert_eq!(
        plan.parent_derived_status,
        ParentGoalStatusRule::derive(&[TaskStatus::Done, TaskStatus::Backlog]).expect("derived")
    );
    assert_eq!(plan.parent_status_after, TaskStatus::Blocked);
}

#[test]
fn split_plan_enforces_child_caps_depth_cycles_and_projects() {
    assert_eq!(
        plan_split(&base_input(Vec::new())),
        Err(SplitError::NoChildren)
    );

    let parent = blocked_parent();
    let existing_child = node(
        2,
        10,
        Some(1),
        TaskKind::Implementation,
        TaskStatus::Backlog,
    );
    let mut input = base_input(vec![draft(Some("b"), "B"), draft(Some("c"), "C")]);
    input.existing_tasks = vec![parent.clone(), existing_child];
    input.limits = SplitLimits::new(2, MAX_SPLIT_DEPTH);
    assert_eq!(
        plan_split(&input),
        Err(SplitError::TooManyChildren {
            existing: 1,
            requested: 2,
            max: 2,
        })
    );

    // Depth: three ancestors means parent depth 3; children would be depth 4.
    let mut chain_parent = node(
        4,
        10,
        Some(3),
        TaskKind::Implementation,
        TaskStatus::Blocked,
    );
    let a1 = node(1, 10, None, TaskKind::Implementation, TaskStatus::Backlog);
    let a2 = node(
        2,
        10,
        Some(1),
        TaskKind::Implementation,
        TaskStatus::Backlog,
    );
    let a3 = node(
        3,
        10,
        Some(2),
        TaskKind::Implementation,
        TaskStatus::Backlog,
    );
    let mut input = SplitPlanInput {
        existing_tasks: vec![a1.clone(), a2.clone(), a3.clone(), chain_parent.clone()],
        parent: chain_parent.clone(),
        parent_priority: 0,
        drafts: vec![draft(Some("d"), "Too deep")],
        limits: SplitLimits::default(),
    };
    assert_eq!(
        plan_split(&input),
        Err(SplitError::DepthExceeded {
            max_depth: MAX_SPLIT_DEPTH
        })
    );
    input.limits = SplitLimits::new(MAX_SPLIT_CHILDREN, MAX_SPLIT_DEPTH + 1);
    assert!(plan_split(&input).is_ok());
    chain_parent.parent_id = Some(chain_parent.id);
    input.parent = chain_parent.clone();
    input.existing_tasks = vec![chain_parent];
    assert_eq!(
        plan_split(&input),
        Err(SplitError::CycleDetected { task_id: tid(4) })
    );

    // Lineage cycle a -> b -> a.
    let cycle_parent = node(
        9,
        10,
        Some(8),
        TaskKind::Implementation,
        TaskStatus::Blocked,
    );
    let ancestor_a = node(
        7,
        10,
        Some(8),
        TaskKind::Implementation,
        TaskStatus::Backlog,
    );
    let ancestor_b = node(
        8,
        10,
        Some(7),
        TaskKind::Implementation,
        TaskStatus::Backlog,
    );
    let input = SplitPlanInput {
        existing_tasks: vec![ancestor_a, ancestor_b, cycle_parent.clone()],
        parent: cycle_parent,
        parent_priority: 0,
        drafts: vec![draft(Some("x"), "Cycle")],
        limits: SplitLimits::default(),
    };
    assert!(matches!(
        plan_split(&input),
        Err(SplitError::CycleDetected { .. })
    ));

    // Missing ancestor, cross-project ancestor and cross-project existing child.
    let mut input = base_input(vec![draft(Some("x"), "Orphan")]);
    input.parent.parent_id = Some(tid(77));
    input.existing_tasks = vec![input.parent.clone()];
    assert_eq!(
        plan_split(&input),
        Err(SplitError::OrphanLineage { task_id: tid(77) })
    );
    let mut input = base_input(vec![draft(Some("x"), "Cross project")]);
    input.parent.parent_id = Some(tid(5));
    input.existing_tasks = vec![
        input.parent.clone(),
        node(5, 99, None, TaskKind::Implementation, TaskStatus::Backlog),
    ];
    assert_eq!(plan_split(&input), Err(SplitError::ProjectMismatch));
    let mut input = base_input(vec![draft(Some("x"), "Cross child")]);
    input.existing_tasks = vec![
        parent.clone(),
        node(
            5,
            99,
            Some(1),
            TaskKind::Implementation,
            TaskStatus::Backlog,
        ),
    ];
    assert_eq!(plan_split(&input), Err(SplitError::ProjectMismatch));
    let self_node = node(
        6,
        10,
        Some(6),
        TaskKind::Implementation,
        TaskStatus::Backlog,
    );
    let mut input = base_input(vec![draft(Some("x"), "Self existing")]);
    input.existing_tasks = vec![parent.clone(), self_node];
    assert_eq!(
        plan_split(&input),
        Err(SplitError::CycleDetected { task_id: tid(6) })
    );

    // Draft self-parent, invalid parent reference, ancestor id reuse and duplicate draft ids.
    let mut self_parent = draft(Some("self"), "Self parent");
    self_parent.draft_id = Some(tid(50));
    self_parent.parent_id = Some(tid(50));
    assert_eq!(
        plan_split(&base_input(vec![self_parent])),
        Err(SplitError::SelfParent { index: 0 })
    );
    let mut wrong_parent = draft(Some("wrong"), "Wrong parent");
    wrong_parent.parent_id = Some(tid(2));
    assert_eq!(
        plan_split(&base_input(vec![wrong_parent])),
        Err(SplitError::InvalidParentReference { index: 0 })
    );
    let mut cycle_draft = draft(Some("cycle"), "Reuse parent id");
    cycle_draft.draft_id = Some(tid(1));
    assert_eq!(
        plan_split(&base_input(vec![cycle_draft])),
        Err(SplitError::CycleDetected { task_id: tid(1) })
    );
    let mut first = draft(Some("d1"), "Draft one");
    first.draft_id = Some(tid(51));
    let mut second = draft(Some("d2"), "Draft two");
    second.draft_id = Some(tid(51));
    assert_eq!(
        plan_split(&base_input(vec![first.clone(), second])),
        Err(SplitError::DuplicateDraftId { index: 1 })
    );
    let mut valid_child = draft(Some("ok"), "Valid child");
    valid_child.parent_id = Some(tid(1));
    valid_child.draft_id = Some(tid(52));
    assert!(plan_split(&base_input(vec![valid_child])).is_ok());
}

#[test]
fn split_plan_validates_keys_titles_text_and_priority() {
    let mut invalid_key = draft(Some("bad key!"), "Title");
    invalid_key.key = Some("bad key!".to_owned());
    assert_eq!(
        plan_split(&base_input(vec![invalid_key])),
        Err(SplitError::InvalidKey { index: 0 })
    );
    let mut empty_key = draft(Some("ok"), "Title");
    empty_key.key = Some("   ".to_owned());
    assert_eq!(
        plan_split(&base_input(vec![empty_key])),
        Err(SplitError::InvalidKey { index: 0 })
    );
    let mut long_key = draft(Some("ok"), "Title");
    long_key.key = Some("a".repeat(65));
    assert_eq!(
        plan_split(&base_input(vec![long_key])),
        Err(SplitError::InvalidKey { index: 0 })
    );
    assert_eq!(
        plan_split(&base_input(vec![draft(Some("a"), "   ")])),
        Err(SplitError::MissingTitle { index: 0 })
    );
    let long_title = "x".repeat(201);
    assert_eq!(
        plan_split(&base_input(vec![draft(Some("a"), &long_title)])),
        Err(SplitError::TitleTooLong {
            index: 0,
            max_chars: 200
        })
    );
    let mut long_description = draft(Some("a"), "Title");
    long_description.description = Some("y".repeat(MAX_SPLIT_TEXT_CHARS + 1));
    assert_eq!(
        plan_split(&base_input(vec![long_description])),
        Err(SplitError::TextTooLong {
            index: 0,
            field: "description",
            max_chars: MAX_SPLIT_TEXT_CHARS
        })
    );
    let mut long_acceptance = draft(Some("a"), "Title");
    long_acceptance.acceptance_criteria = Some("z".repeat(MAX_SPLIT_TEXT_CHARS + 1));
    assert_eq!(
        plan_split(&base_input(vec![long_acceptance])),
        Err(SplitError::TextTooLong {
            index: 0,
            field: "acceptance_criteria",
            max_chars: MAX_SPLIT_TEXT_CHARS
        })
    );
    let mut bad_priority = draft(Some("a"), "Title");
    bad_priority.priority = Some(1_000_001);
    assert_eq!(
        plan_split(&base_input(vec![bad_priority])),
        Err(SplitError::InvalidPriority { index: 0 })
    );
}

#[test]
fn findings_convert_to_stable_keys_order_and_plans() {
    let findings = vec![
        SplitFinding {
            key: None,
            file: "src/ui.rs".to_owned(),
            line: Some(20),
            severity: ReviewFindingSeverity::Minor,
            message: "Rename this variable".to_owned(),
        },
        SplitFinding {
            key: None,
            file: "src/parser.rs".to_owned(),
            line: Some(12),
            severity: ReviewFindingSeverity::Blocker,
            message: "Panic on empty input atr_pat_TEST_finding_secret_0123456789abcdefghij"
                .to_owned(),
        },
        SplitFinding {
            key: None,
            file: "src/api.rs".to_owned(),
            line: None,
            severity: ReviewFindingSeverity::Major,
            message: "Return 400 for invalid ids".to_owned(),
        },
    ];
    let limits = SplitLimits::default();
    let forward = drafts_from_findings(&findings, &limits).expect("forward drafts");
    let mut reversed_findings = findings.clone();
    reversed_findings.reverse();
    let reversed = drafts_from_findings(&reversed_findings, &limits).expect("reversed drafts");
    assert_eq!(forward, reversed);
    assert_eq!(forward.len(), 3);
    let keys: Vec<&str> = forward
        .iter()
        .filter_map(|draft| draft.key.as_deref())
        .collect();
    assert!(keys.iter().all(|key| key.starts_with("finding-")));
    assert_eq!(keys.len(), 3);
    let plan_forward = plan_split(&SplitPlanInput {
        parent: blocked_parent(),
        parent_priority: 2,
        existing_tasks: vec![blocked_parent()],
        drafts: forward,
        limits,
    })
    .expect("forward plan");
    let plan_reversed = plan_split(&SplitPlanInput {
        parent: blocked_parent(),
        parent_priority: 2,
        existing_tasks: vec![blocked_parent()],
        drafts: reversed,
        limits,
    })
    .expect("reversed plan");
    assert_eq!(plan_forward, plan_reversed);
    let serialized_plan = format!("{plan_forward:?}");
    assert!(serialized_plan.contains("[REDACTED]"));
    assert!(!serialized_plan.contains("TEST_finding_secret"));
    assert!(!serialized_plan.contains("atr_pat_TEST_finding"));
    for child in &plan_forward.children {
        assert_eq!(child.status, TaskStatus::Backlog);
    }
    let explicit = drafts_from_findings(
        &[SplitFinding {
            key: Some("finding-custom".to_owned()),
            file: String::new(),
            line: None,
            severity: ReviewFindingSeverity::Major,
            message: "Fix it".to_owned(),
        }],
        &limits,
    )
    .expect("explicit key");
    assert_eq!(explicit[0].key.as_deref(), Some("finding-custom"));

    assert_eq!(
        drafts_from_findings(&[], &limits),
        Err(SplitError::NoChildren)
    );
    assert_eq!(
        drafts_from_findings(
            &[SplitFinding {
                key: None,
                file: String::new(),
                line: None,
                severity: ReviewFindingSeverity::Blocker,
                message: "   ".to_owned(),
            }],
            &limits
        ),
        Err(SplitError::EmptyFinding { index: 0 })
    );
    let too_many: Vec<SplitFinding> = (0..=MAX_SPLIT_CHILDREN)
        .map(|index| SplitFinding {
            key: None,
            file: "src/lib.rs".to_owned(),
            line: Some(u32::try_from(index).unwrap_or(u32::MAX) + 1),
            severity: ReviewFindingSeverity::Major,
            message: format!("Finding {index}"),
        })
        .collect();
    assert!(matches!(
        drafts_from_findings(&too_many, &limits),
        Err(SplitError::TooManyChildren { .. })
    ));
}

#[test]
fn retry_guidance_is_trimmed_redacted_and_bounded() {
    assert_eq!(validate_retry_guidance(None), Ok(None));
    assert_eq!(validate_retry_guidance(Some("   \n\t ")), Ok(None));
    assert_eq!(
        validate_retry_guidance(Some("  Focus on the failing test\n")),
        Ok(Some("Focus on the failing test".to_owned()))
    );
    let secret_input = concat!(
        "Use atr_pat_TEST_retry_secret_0123456789abcdefghij and ",
        "password=TEST_retry_password and postgres://user:TEST_retry_dbpass@db/atrium"
    );
    let sanitized = validate_retry_guidance(Some(secret_input))
        .expect("valid guidance")
        .expect("guidance present");
    for secret in [
        "atr_pat_TEST_retry_secret_0123456789abcdefghij",
        "TEST_retry_password",
        "TEST_retry_dbpass",
    ] {
        assert!(!sanitized.contains(secret), "leaked {secret}: {sanitized}");
    }
    assert!(sanitized.contains("[REDACTED]"));
    let exact = "a".repeat(MAX_RETRY_GUIDANCE_CHARS);
    assert_eq!(
        validate_retry_guidance(Some(&exact)),
        Ok(Some(exact.clone()))
    );
    let over = "a".repeat(MAX_RETRY_GUIDANCE_CHARS + 1);
    assert_eq!(
        validate_retry_guidance(Some(&over)),
        Err(SplitError::RetryGuidanceTooLong {
            max_chars: MAX_RETRY_GUIDANCE_CHARS
        })
    );
    let control = validate_retry_guidance(Some("line\u{0000}break"))
        .expect("valid after scrub")
        .expect("present");
    assert!(!control.contains('\u{0000}'));
}

#[test]
fn unblock_plan_requires_explicit_bounded_grant_and_blocked_state() {
    let base = UnblockInput {
        status: TaskStatus::Blocked,
        kind: TaskKind::Implementation,
        attempts_used: 3,
        max_attempts: 3,
        infra_attempts: 1,
        max_infra_attempts: 5,
        reset_signature_streak: false,
        grant_extra_attempts: 0,
    };
    assert_eq!(
        plan_unblock(&base),
        Err(SplitError::UnblockGrantRequired {
            attempts_used: 3,
            max_attempts: 3
        })
    );
    let granted = plan_unblock(&UnblockInput {
        grant_extra_attempts: 1,
        reset_signature_streak: true,
        ..base
    })
    .expect("explicit grant");
    assert_eq!(granted.next_status, TaskStatus::Ready);
    assert_eq!(granted.max_attempts_after, 4);
    assert_eq!(granted.budget.agent_attempts, 3);
    assert_eq!(granted.budget.max_attempts, 4);
    assert_eq!(granted.budget.infrastructure_attempts, 1);
    assert!(granted.reset_signature_streak);
    assert_eq!(granted.grant_extra_attempts, 1);

    let normal = UnblockInput {
        attempts_used: 1,
        max_attempts: 3,
        ..base
    };
    let plan = plan_unblock(&normal).expect("budget remains");
    assert_eq!(plan.next_status, TaskStatus::Ready);
    assert_eq!(plan.max_attempts_after, 3);
    assert!(!plan.reset_signature_streak);

    assert_eq!(
        plan_unblock(&UnblockInput {
            grant_extra_attempts: MAX_UNBLOCK_EXTRA_ATTEMPTS + 1,
            ..normal
        }),
        Err(SplitError::UnblockExtraAttemptsOutOfRange {
            max: MAX_UNBLOCK_EXTRA_ATTEMPTS
        })
    );
    assert_eq!(
        plan_unblock(&UnblockInput {
            attempts_used: 98,
            max_attempts: MAX_TASK_MAX_ATTEMPTS - 1,
            grant_extra_attempts: 5,
            ..base
        }),
        Err(SplitError::UnblockMaxAttemptsExceeded {
            max: MAX_TASK_MAX_ATTEMPTS
        })
    );
    for status in [
        TaskStatus::Backlog,
        TaskStatus::Ready,
        TaskStatus::Running,
        TaskStatus::Review,
        TaskStatus::Done,
        TaskStatus::Cancelled,
    ] {
        assert_eq!(
            plan_unblock(&UnblockInput { status, ..normal }),
            Err(SplitError::UnblockInvalidState {
                from: status,
                kind: TaskKind::Implementation
            })
        );
    }
    for kind in [
        TaskKind::Implementation,
        TaskKind::VisualTask,
        TaskKind::Audit,
        TaskKind::DesignStudy,
    ] {
        assert!(plan_unblock(&UnblockInput { kind, ..normal }).is_ok());
    }
}

#[test]
fn gate_regression_matrix_uses_core_signature_and_policy() {
    let evidence = ReviewEvidence {
        verdict: Some(ReviewVerdict::Reject),
        error_code: None,
        summary: Some("Parser needs work".to_owned()),
        findings: vec![
            ReviewFinding::new(
                "src/parser.rs",
                Some(12),
                ReviewFindingSeverity::Blocker,
                "Null dereference",
            ),
            ReviewFinding::new(
                "src/parser.rs",
                Some(7),
                ReviewFindingSeverity::Major,
                "Missing test",
            ),
        ],
        error: None,
        feedback: Some("Fix the parser".to_owned()),
    };
    let signature = ReviewFeedbackSignature::compute(&evidence).expect("signature");
    let formatting_variant = ReviewEvidence {
        summary: Some("  Parser \n needs\twork ".to_owned()),
        findings: vec![
            ReviewFinding::new(
                "  src/parser.rs ",
                Some(7),
                ReviewFindingSeverity::Major,
                " Missing   test ",
            ),
            ReviewFinding::new(
                "src/parser.rs",
                Some(12),
                ReviewFindingSeverity::Blocker,
                "Null dereference".to_owned(),
            ),
            ReviewFinding::new("README.md", Some(1), ReviewFindingSeverity::Nit, "Typos"),
        ],
        feedback: Some("Fix   the parser".to_owned()),
        ..evidence.clone()
    };
    assert_eq!(
        ReviewFeedbackSignature::compute(&formatting_variant).as_deref(),
        Some(signature.as_str()),
        "formatting-only changes keep the same signature"
    );
    let mut progress = evidence.clone();
    progress.feedback = Some("Fix the parser and add empty-input test".to_owned());
    let progress_signature = ReviewFeedbackSignature::compute(&progress).expect("progress");
    assert_ne!(progress_signature, signature);

    let history = ReviewFeedbackHistory::new(vec![signature.clone(), signature.clone()]);
    assert_eq!(history.consecutive_same_signature(&signature), 2);
    assert_eq!(history.same_signature_repeat(&signature), 3);
    assert_eq!(history.distinct_signature_count(Some(&signature)), 1);
    let history_with_progress = history.with_signature(progress_signature.clone());
    assert_eq!(
        history_with_progress.consecutive_same_signature(&progress_signature),
        1
    );
    assert_eq!(
        history_with_progress.distinct_signature_count(Some(&progress_signature)),
        2
    );
    assert_eq!(
        history.distinct_signature_count(Some(&progress_signature)),
        2
    );

    let limits = ReviewFeedbackLimits::DEFAULT;
    let evaluate = |input: ReviewFeedbackInput| ReviewFeedbackPolicy::evaluate(&input, &limits);
    let retry = evaluate(ReviewFeedbackInput {
        signature: Some(progress_signature.clone()),
        same_signature_repeat: 1,
        distinct_signatures: 2,
        independent_blockers: 1,
        ..ReviewFeedbackInput::default()
    });
    assert_eq!(retry.action, ReviewFeedbackAction::Retry);
    assert_eq!(retry.reason, ReviewFeedbackReason::NewFeedback);
    assert_eq!(retry.next_status, TaskStatus::Ready);

    let repeated = evaluate(ReviewFeedbackInput {
        signature: Some(signature.clone()),
        same_signature_repeat: 2,
        distinct_signatures: 1,
        independent_blockers: 0,
        ..ReviewFeedbackInput::default()
    });
    assert_eq!(repeated.action, ReviewFeedbackAction::Split);
    assert_eq!(repeated.reason, ReviewFeedbackReason::SameSignature);
    assert_eq!(repeated.next_status, TaskStatus::Blocked);

    let blockers = evaluate(ReviewFeedbackInput {
        signature: Some(signature.clone()),
        same_signature_repeat: 1,
        distinct_signatures: 1,
        independent_blockers: 2,
        ..ReviewFeedbackInput::default()
    });
    assert_eq!(blockers.reason, ReviewFeedbackReason::MultipleBlockers);
    assert_eq!(blockers.next_status, TaskStatus::Blocked);

    let distinct = evaluate(ReviewFeedbackInput {
        signature: Some(signature.clone()),
        same_signature_repeat: 1,
        distinct_signatures: 13,
        independent_blockers: 0,
        ..ReviewFeedbackInput::default()
    });
    assert_eq!(
        distinct.reason,
        ReviewFeedbackReason::DistinctSignatureLimit
    );

    let exhausted = evaluate(ReviewFeedbackInput {
        signature: Some(progress_signature.clone()),
        same_signature_repeat: 1,
        distinct_signatures: 1,
        independent_blockers: 0,
        agent_budget_exhausted: true,
        ..ReviewFeedbackInput::default()
    });
    assert_eq!(exhausted.action, ReviewFeedbackAction::Block);
    assert_eq!(exhausted.reason, ReviewFeedbackReason::AgentBudget);

    let budget = evaluate(ReviewFeedbackInput {
        signature: Some(progress_signature.clone()),
        same_signature_repeat: 1,
        distinct_signatures: 1,
        independent_blockers: 0,
        budget_exhausted: true,
        ..ReviewFeedbackInput::default()
    });
    assert_eq!(budget.reason, ReviewFeedbackReason::BudgetExhausted);
    assert_eq!(budget.next_status, TaskStatus::Blocked);

    let config = evaluate(ReviewFeedbackInput {
        configuration_failure: true,
        ..ReviewFeedbackInput::default()
    });
    assert_eq!(config.action, ReviewFeedbackAction::Block);
    assert_eq!(config.reason, ReviewFeedbackReason::ConfigurationFailure);

    let strict_zero = ReviewFeedbackLimits {
        same_signature_limit: 0,
        ..limits
    };
    assert_eq!(
        ReviewFeedbackPolicy::evaluate(
            &ReviewFeedbackInput {
                signature: Some(signature.clone()),
                same_signature_repeat: 1,
                distinct_signatures: 1,
                ..ReviewFeedbackInput::default()
            },
            &strict_zero
        )
        .reason,
        ReviewFeedbackReason::SameSignature
    );
    let disabled = ReviewFeedbackLimits {
        same_signature_limit: -1,
        max_distinct_attempts: 0,
        multiple_blocker_limit: 0,
    };
    let disabled_resolution = ReviewFeedbackPolicy::evaluate(
        &ReviewFeedbackInput {
            signature: Some(signature),
            same_signature_repeat: 99,
            distinct_signatures: 99,
            independent_blockers: 99,
            ..ReviewFeedbackInput::default()
        },
        &disabled,
    );
    assert_eq!(disabled_resolution.action, ReviewFeedbackAction::Retry);
    assert_eq!(disabled_resolution.next_status, TaskStatus::Ready);
}

#[test]
fn gate_regression_matrix_infra_never_consumes_attempts_or_streak() {
    // Claimed attempt: 1 of 3, 0 infra failures.
    let claimed = AttemptBudget {
        agent_attempts: 1,
        max_attempts: 3,
        infrastructure_attempts: 0,
        max_infrastructure_attempts: 5,
    };
    for reason in [
        FailureReason::WorkerOffline,
        FailureReason::OpencodeOffline,
        FailureReason::WorktreeFailed,
        FailureReason::Timeout,
        FailureReason::LeaseExpired,
        FailureReason::LeaseLost,
        FailureReason::SandboxUnavailable,
        FailureReason::RendererEnvironmentFailed,
        FailureReason::ArtifactIoFailed,
        FailureReason::Infrastructure,
    ] {
        let resolution = claimed.apply_failure(reason, None);
        assert_eq!(resolution.failure_class, FailureClass::Infrastructure);
        assert_eq!(resolution.action, atrium_core::FailureAction::Retry);
        assert_eq!(resolution.next_status, TaskStatus::Ready);
        assert_eq!(resolution.budget.agent_attempts, 0, "attempt refunded");
        assert_eq!(resolution.budget.infrastructure_attempts, 1);
    }
    // MSB3026/3027 feedback reclassifies VerifyFailed as infrastructure without attempt spend.
    let lock_resolution = claimed.apply_failure(
        FailureReason::VerifyFailed,
        Some("error MSB3026: could not copy locked DLL"),
    );
    assert_eq!(lock_resolution.failure_class, FailureClass::Infrastructure);
    assert_eq!(lock_resolution.budget.agent_attempts, 0);
    assert_eq!(
        classify_failure(FailureReason::VerifyFailed, Some("msb3027")),
        FailureClass::Infrastructure
    );
    assert!(RunFailureClassifier::is_infrastructure(
        FailureReason::VerifyFailed,
        Some("MSB3026")
    ));

    // Infrastructure budget exhaustion still never consumes an agent attempt.
    let exhausted_infra = AttemptBudget {
        agent_attempts: 1,
        max_attempts: 3,
        infrastructure_attempts: 4,
        max_infrastructure_attempts: 5,
    };
    let resolution = exhausted_infra.apply_failure(FailureReason::Timeout, None);
    assert_eq!(resolution.action, atrium_core::FailureAction::Block);
    assert_eq!(
        resolution.block_reason,
        Some(BlockReason::InfrastructureExhausted)
    );
    assert_eq!(resolution.budget.agent_attempts, 0);
    assert_eq!(resolution.budget.infrastructure_attempts, 5);

    // Task/review failures keep the spent attempt and block only when the agent budget is spent.
    let task_retry = claimed.apply_failure(FailureReason::VerifyFailed, Some("tests failed"));
    assert_eq!(task_retry.failure_class, FailureClass::TaskAttributable);
    assert_eq!(task_retry.action, atrium_core::FailureAction::Retry);
    assert_eq!(task_retry.budget.agent_attempts, 1);
    let review_retry = claimed.apply_failure(FailureReason::ReviewRejected, Some("fix it"));
    assert_eq!(review_retry.failure_class, FailureClass::ReviewRejection);
    assert_eq!(review_retry.budget.agent_attempts, 1);
    let exhausted = AttemptBudget {
        agent_attempts: 3,
        max_attempts: 3,
        infrastructure_attempts: 0,
        max_infrastructure_attempts: 5,
    };
    let task_exhausted = exhausted.apply_failure(FailureReason::OpencodeFailed, Some("failed"));
    assert_eq!(task_exhausted.action, atrium_core::FailureAction::Block);
    assert_eq!(task_exhausted.block_reason, Some(BlockReason::MaxAttempts));

    // Configuration and budget failures block without automatic retry.
    let config = claimed.apply_failure(FailureReason::ReviewerConfigFailed, Some("bad config"));
    assert_eq!(config.action, atrium_core::FailureAction::Block);
    assert_eq!(config.block_reason, Some(BlockReason::ConfigurationFailure));
    let budget_block = claimed.apply_failure(FailureReason::BudgetExhausted, None);
    assert_eq!(
        budget_block.block_reason,
        Some(BlockReason::BudgetExhausted)
    );

    // Repeated failure gate: infrastructure failures never advance the streak.
    let gate = RepeatedFailureGate::new(2);
    let after_infra = gate
        .observe(FailureReason::Timeout, None)
        .observe(FailureReason::WorkerOffline, None)
        .observe(FailureReason::VerifyFailed, Some("MSB3026 locked"));
    assert_eq!(after_infra.consecutive_task_failures, 0);
    let after_task = after_infra.observe(FailureReason::VerifyFailed, Some("assert failed"));
    assert_eq!(after_task.consecutive_task_failures, 1);
    let after_review = after_task.observe(FailureReason::ReviewRejected, None);
    assert_eq!(
        after_review.consecutive_task_failures, 1,
        "review rejections are routine autonomous iteration and must not trip the gate"
    );
    assert!(!after_review.is_tripped());
    let after_config = after_review
        .observe(FailureReason::ConfigurationFailed, None)
        .observe(FailureReason::ReviewerConfigFailed, None)
        .observe(FailureReason::BudgetExhausted, None);
    assert_eq!(after_config, after_task, "configuration has its own gate");
    assert!(!after_config.is_tripped());
    let tripped = after_config.observe(FailureReason::VerifyFailed, Some("another test failed"));
    assert_eq!(tripped.consecutive_task_failures, 2);
    assert!(tripped.is_tripped());
    assert!(
        !tripped
            .observe(FailureReason::Timeout, None)
            .reset()
            .is_tripped()
    );
}
