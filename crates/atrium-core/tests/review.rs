//! Pure unit tests for `atrium-core` (review).

use atrium_core::{
    ReviewEvidence, ReviewFeedbackAction, ReviewFeedbackHistory, ReviewFeedbackInput,
    ReviewFeedbackLimits, ReviewFeedbackPolicy, ReviewFeedbackReason, ReviewFeedbackSignature,
    ReviewFinding, ReviewFindingSeverity, ReviewResolution, ReviewVerdict, TaskStatus,
};

fn sample_evidence() -> ReviewEvidence {
    ReviewEvidence {
        verdict: Some(ReviewVerdict::Reject),
        error_code: None,
        summary: Some("The parser needs a guard.".to_owned()),
        findings: vec![
            ReviewFinding::new(
                "src/Parser.cs",
                Some(42),
                ReviewFindingSeverity::Blocker,
                "Null dereference",
            ),
            ReviewFinding::new(
                "src/Parser.cs",
                Some(7),
                ReviewFindingSeverity::Major,
                "Missing test",
            ),
            ReviewFinding::new("README.md", Some(1), ReviewFindingSeverity::Nit, "Typo"),
        ],
        error: None,
        feedback: Some("Add the guard and the test.".to_owned()),
    }
}

fn is_lower_hex(value: &str) -> bool {
    value
        .bytes()
        .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn sample_input() -> ReviewFeedbackInput {
    ReviewFeedbackInput {
        signature: Some("abc123".to_owned()),
        requires_human_evidence: false,
        prior_recovery_unblocks: 0,
        same_signature_repeat: 1,
        distinct_signatures: 1,
        independent_blockers: 0,
        agent_budget_exhausted: false,
        budget_exhausted: false,
        configuration_failure: false,
    }
}

#[test]
fn recovery_priority_and_streak_boundary() {
    let history = ReviewFeedbackHistory {
        signatures: vec![],
        before_reset: vec!["a".into(), "b".into(), "a".into()],
    };
    assert_eq!(history.same_signature_repeat("a"), 1);
    assert_eq!(history.distinct_signature_count(Some("a")), 2);
    assert_eq!(
        history
            .with_signature("a")
            .distinct_signature_count(Some("c")),
        3
    );
    let evaluate = |input: &ReviewFeedbackInput| {
        ReviewFeedbackPolicy::evaluate(input, &ReviewFeedbackLimits::DEFAULT)
    };
    let mut input = ReviewFeedbackInput {
        requires_human_evidence: true,
        ..sample_input()
    };
    assert_eq!(
        evaluate(&input).reason,
        ReviewFeedbackReason::ExternalDependency
    );
    input.distinct_signatures = 13;
    input.prior_recovery_unblocks = 2;
    input.agent_budget_exhausted = true;
    input.independent_blockers = 2;
    input.budget_exhausted = true;
    assert!(evaluate(&input).is_block());
    assert_eq!(
        evaluate(&input).reason,
        ReviewFeedbackReason::ExternalDependency
    );
    input.requires_human_evidence = false;
    assert_eq!(
        evaluate(&input).reason,
        ReviewFeedbackReason::BudgetExhausted
    );
    input.budget_exhausted = false;
    assert!(evaluate(&input).is_split());
    assert_eq!(
        evaluate(&input).reason,
        ReviewFeedbackReason::ScopeBudgetEscalation
    );
    let progress = ReviewFeedbackInput {
        prior_recovery_unblocks: 2,
        ..sample_input()
    };
    assert!(evaluate(&progress).is_retry());
}

#[test]
fn recovery_external_signal_is_conservative_and_wins_mixed_feedback() {
    for (text, external) in [
        ("Add regression tests for deployment-owner evidence.", false),
        ("No deployment-owner evidence is required.", false),
        ("Deployment-owner evidence is not required.", false),
        (
            "Document the historical image digest and build commit.",
            false,
        ),
        (
            "Requires deployment-owner evidence for the historical image.",
            true,
        ),
        (
            "Fix the parser. Deployment-owner evidence is required.",
            true,
        ),
        (
            "Only the deployment owner can provide the historical build commit.",
            true,
        ),
    ] {
        let input = ReviewFeedbackInput {
            requires_human_evidence: ReviewFeedbackPolicy::requires_human_evidence(text),
            ..sample_input()
        };
        let result = ReviewFeedbackPolicy::evaluate(&input, &ReviewFeedbackLimits::DEFAULT);
        assert_eq!(result.is_block(), external, "{text}");
        assert_eq!(result.is_retry(), !external, "{text}");
    }
}

#[test]
fn missing_verdict_produces_no_signature() {
    let mut evidence = sample_evidence();
    evidence.verdict = None;
    assert_eq!(ReviewFeedbackSignature::compute(&evidence), None);
    assert_eq!(
        ReviewFeedbackSignature::compute_parts(None, None, None, &[], None, None),
        None
    );
}

#[test]
fn signature_is_64_lowercase_hex_and_pinned_for_known_evidence() {
    let signature =
        ReviewFeedbackSignature::compute(&sample_evidence()).expect("verdict is present");
    assert_eq!(signature.len(), ReviewFeedbackSignature::LENGTH);
    assert!(is_lower_hex(&signature));
    assert_eq!(
        signature,
        "443ae229ab36e2246decf0eec74995ea47355f17e7895345706ea80495fa2e82"
    );
    assert_eq!(
        ReviewFeedbackSignature::compute(&sample_evidence()).as_deref(),
        Some(signature.as_str())
    );
}

#[test]
fn signature_is_independent_of_finding_order_and_minor_findings() {
    let baseline = ReviewFeedbackSignature::compute(&sample_evidence()).expect("signature");

    let mut reordered = sample_evidence();
    reordered.findings = vec![
        ReviewFinding::new(
            "src/Parser.cs",
            Some(7),
            ReviewFindingSeverity::Major,
            "Missing test",
        ),
        ReviewFinding::new(
            "src/Parser.cs",
            Some(42),
            ReviewFindingSeverity::Blocker,
            "Null dereference",
        ),
        ReviewFinding::new(
            "README.md",
            Some(1),
            ReviewFindingSeverity::Minor,
            "Different minor finding",
        ),
    ];
    assert_eq!(
        ReviewFeedbackSignature::compute(&reordered),
        Some(baseline.clone())
    );

    let mut without_small = sample_evidence();
    without_small
        .findings
        .retain(|finding| finding.severity == ReviewFindingSeverity::Blocker);
    // Removing Major changes the signature; check that explicitly, then check Nit-only changes.
    assert_ne!(
        ReviewFeedbackSignature::compute(&without_small),
        Some(baseline.clone())
    );

    let mut nit_changed = sample_evidence();
    nit_changed.findings[2].message = "Completely different nit".to_owned();
    assert_eq!(
        ReviewFeedbackSignature::compute(&nit_changed),
        Some(baseline.clone())
    );
}

#[test]
fn signature_normalizes_whitespace_in_text_fields() {
    let baseline = ReviewFeedbackSignature::compute(&sample_evidence()).expect("signature");

    let mut padded = sample_evidence();
    padded.summary = Some("  The \t parser\n needs   a guard.  ".to_owned());
    padded.feedback = Some(" Add the guard   and the test. ".to_owned());
    padded.findings[0].message = " Null   dereference ".to_owned();
    padded.findings[1].file = "  src/Parser.cs  ".to_owned();
    assert_eq!(
        ReviewFeedbackSignature::compute(&padded),
        Some(baseline.clone())
    );

    let mut missing_text = sample_evidence();
    missing_text.summary = Some(String::new());
    missing_text.feedback = Some("   ".to_owned());
    let mut blank_text = sample_evidence();
    blank_text.summary = None;
    blank_text.feedback = None;
    assert_eq!(
        ReviewFeedbackSignature::compute(&missing_text),
        ReviewFeedbackSignature::compute(&blank_text)
    );
    assert_ne!(
        ReviewFeedbackSignature::compute(&missing_text),
        Some(baseline)
    );
}

#[test]
fn signature_changes_when_any_significant_evidence_changes() {
    let baseline = ReviewFeedbackSignature::compute(&sample_evidence()).expect("signature");

    let mut changed = sample_evidence();
    changed.verdict = Some(ReviewVerdict::Error);
    assert_ne!(
        ReviewFeedbackSignature::compute(&changed),
        Some(baseline.clone())
    );

    let mut changed = sample_evidence();
    changed.error_code = Some("ReviewTimeout".to_owned());
    assert_ne!(
        ReviewFeedbackSignature::compute(&changed),
        Some(baseline.clone())
    );

    let mut changed = sample_evidence();
    changed.summary = Some("Different summary".to_owned());
    assert_ne!(
        ReviewFeedbackSignature::compute(&changed),
        Some(baseline.clone())
    );

    let mut changed = sample_evidence();
    changed.feedback = Some("Different feedback".to_owned());
    assert_ne!(
        ReviewFeedbackSignature::compute(&changed),
        Some(baseline.clone())
    );

    let mut changed = sample_evidence();
    changed.error = Some("Reviewer failed".to_owned());
    assert_ne!(
        ReviewFeedbackSignature::compute(&changed),
        Some(baseline.clone())
    );

    let mut changed = sample_evidence();
    changed.findings[0].severity = ReviewFindingSeverity::Major;
    assert_ne!(
        ReviewFeedbackSignature::compute(&changed),
        Some(baseline.clone())
    );

    let mut changed = sample_evidence();
    changed.findings[0].line = None;
    assert_ne!(
        ReviewFeedbackSignature::compute(&changed),
        Some(baseline.clone())
    );

    let mut changed = sample_evidence();
    changed.findings[0].file = "src/Other.cs".to_owned();
    assert_ne!(
        ReviewFeedbackSignature::compute(&changed),
        Some(baseline.clone())
    );

    let mut changed = sample_evidence();
    changed.findings[0].message = "Use-after-free".to_owned();
    assert_ne!(ReviewFeedbackSignature::compute(&changed), Some(baseline));
}

#[test]
fn signature_parts_match_structured_evidence_and_line_optionality() {
    let evidence = sample_evidence();
    let from_parts = ReviewFeedbackSignature::compute_parts(
        evidence.verdict,
        evidence.error_code.as_deref(),
        evidence.summary.as_deref(),
        &evidence.findings,
        evidence.error.as_deref(),
        evidence.feedback.as_deref(),
    );
    assert_eq!(from_parts, ReviewFeedbackSignature::compute(&evidence));

    let mut with_line = sample_evidence();
    with_line.findings = vec![ReviewFinding::new(
        "a.rs",
        Some(10),
        ReviewFindingSeverity::Blocker,
        "msg",
    )];
    let mut without_line = sample_evidence();
    without_line.findings = vec![ReviewFinding::new(
        "a.rs",
        None,
        ReviewFindingSeverity::Blocker,
        "msg",
    )];
    assert_ne!(
        ReviewFeedbackSignature::compute(&with_line),
        ReviewFeedbackSignature::compute(&without_line)
    );
    assert!(!ReviewFindingSeverity::Minor.is_significant());
    assert!(!ReviewFindingSeverity::Nit.is_significant());
    assert!(ReviewFindingSeverity::Blocker.is_significant());
    assert!(ReviewFindingSeverity::Major.is_significant());
}

#[test]
fn signature_shorten_is_bounded_and_trimmed() {
    let long = "443ae229ab36e2246decf0eec74995ea";
    assert_eq!(ReviewFeedbackSignature::shorten(long), "443ae229ab36");
    assert_eq!(ReviewFeedbackSignature::shorten("  abcdef  "), "abcdef");
    assert_eq!(ReviewFeedbackSignature::shorten(""), "");
    assert_eq!(ReviewFeedbackSignature::shorten("  shortsig  ").len(), 8);
    assert_eq!(
        ReviewFeedbackSignature::shorten(&"é".repeat(20))
            .chars()
            .count(),
        ReviewFeedbackSignature::SHORT_LENGTH
    );
}

#[test]
fn feedback_history_counts_consecutive_repeats_and_distinct_signatures() {
    let history = ReviewFeedbackHistory::new(vec![
        "sig-a".to_owned(),
        "sig-a".to_owned(),
        "sig-b".to_owned(),
        "sig-a".to_owned(),
    ]);
    assert_eq!(history.consecutive_same_signature("sig-a"), 2);
    assert_eq!(history.same_signature_repeat("sig-a"), 3);
    assert_eq!(history.consecutive_same_signature("sig-b"), 0);
    assert_eq!(history.same_signature_repeat("sig-b"), 1);
    assert_eq!(history.distinct_signature_count(Some("sig-a")), 2);
    assert_eq!(history.distinct_signature_count(Some("sig-c")), 3);
    assert_eq!(history.distinct_signature_count(None), 2);

    let empty = ReviewFeedbackHistory::default();
    assert_eq!(empty.consecutive_same_signature("sig"), 0);
    assert_eq!(empty.same_signature_repeat("sig"), 1);
    assert_eq!(empty.same_signature_repeat("   "), 1);
    assert_eq!(empty.consecutive_same_signature(""), 0);
    assert_eq!(empty.distinct_signature_count(None), 1);
    assert_eq!(empty.distinct_signature_count(Some("")), 1);
    assert_eq!(empty.distinct_signature_count(Some("sig")), 1);

    let updated = empty.with_signature("sig-x");
    assert_eq!(updated.signatures, vec!["sig-x".to_owned()]);
    assert_eq!(updated.consecutive_same_signature("sig-x"), 1);
    assert_eq!(updated.same_signature_repeat("sig-x"), 2);
    let repeated = updated.with_signature("sig-x");
    assert_eq!(repeated.consecutive_same_signature("sig-x"), 2);
    assert_eq!(repeated.same_signature_repeat("sig-x"), 3);
    assert_eq!(repeated.distinct_signature_count(Some("sig-x")), 1);

    let decision_input = ReviewFeedbackInput {
        signature: Some("sig-x".to_owned()),
        same_signature_repeat: updated.same_signature_repeat("sig-x"),
        distinct_signatures: updated.distinct_signature_count(Some("sig-x")),
        ..ReviewFeedbackInput::default()
    };
    let resolution =
        ReviewFeedbackPolicy::evaluate(&decision_input, &ReviewFeedbackLimits::DEFAULT);
    assert_eq!(resolution.action, ReviewFeedbackAction::Split);
    assert_eq!(resolution.reason, ReviewFeedbackReason::SameSignature);
}

#[test]
fn new_signature_under_limits_returns_task_to_ready_with_feedback() {
    let input = sample_input();
    let resolution = ReviewFeedbackPolicy::evaluate(&input, &ReviewFeedbackLimits::DEFAULT);
    assert_eq!(resolution.action, ReviewFeedbackAction::Retry);
    assert_eq!(resolution.reason, ReviewFeedbackReason::NewFeedback);
    assert_eq!(resolution.next_status, TaskStatus::Ready);
    assert_eq!(resolution.signature.as_deref(), Some("abc123"));
    assert_eq!(resolution.same_signature_repeat, 1);
    assert_eq!(resolution.distinct_signatures, 1);
    assert_eq!(resolution.independent_blockers, 0);
    assert!(resolution.is_retry());
    assert!(!resolution.is_split());
    assert!(!resolution.is_block());

    let mut exhausted_at_limit = sample_input();
    exhausted_at_limit.same_signature_repeat = 1;
    exhausted_at_limit.distinct_signatures = 12;
    let resolution =
        ReviewFeedbackPolicy::evaluate(&exhausted_at_limit, &ReviewFeedbackLimits::DEFAULT);
    assert!(resolution.is_retry());
}

#[test]
fn repeated_signature_beyond_limit_splits_and_blocks_original_task() {
    let mut input = sample_input();
    input.same_signature_repeat = 2;
    let resolution = ReviewFeedbackPolicy::evaluate(&input, &ReviewFeedbackLimits::DEFAULT);
    assert_eq!(resolution.action, ReviewFeedbackAction::Split);
    assert_eq!(resolution.reason, ReviewFeedbackReason::SameSignature);
    assert_eq!(resolution.next_status, TaskStatus::Blocked);
    assert!(resolution.is_split());
    assert!(!resolution.is_retry());

    let limits = ReviewFeedbackLimits {
        same_signature_limit: 0,
        max_distinct_attempts: 4,
        multiple_blocker_limit: 0,
    };
    let first_occurrence = ReviewFeedbackPolicy::evaluate(&sample_input(), &limits);
    assert_eq!(first_occurrence.action, ReviewFeedbackAction::Split);
    assert_eq!(first_occurrence.reason, ReviewFeedbackReason::SameSignature);

    let disabled = ReviewFeedbackLimits {
        same_signature_limit: -1,
        max_distinct_attempts: 4,
        multiple_blocker_limit: 0,
    };
    let mut repeated = sample_input();
    repeated.same_signature_repeat = 50;
    let resolution = ReviewFeedbackPolicy::evaluate(&repeated, &disabled);
    assert!(resolution.is_retry());
}

#[test]
fn distinct_signature_cap_splits_oversized_feedback_churn() {
    let mut input = sample_input();
    input.distinct_signatures = 13;
    let resolution = ReviewFeedbackPolicy::evaluate(&input, &ReviewFeedbackLimits::DEFAULT);
    assert_eq!(resolution.action, ReviewFeedbackAction::Split);
    assert_eq!(
        resolution.reason,
        ReviewFeedbackReason::DistinctSignatureLimit
    );
    assert_eq!(resolution.next_status, TaskStatus::Blocked);

    let disabled = ReviewFeedbackLimits {
        same_signature_limit: 1,
        max_distinct_attempts: 0,
        multiple_blocker_limit: 0,
    };
    let mut churn = sample_input();
    churn.distinct_signatures = 99;
    assert!(ReviewFeedbackPolicy::evaluate(&churn, &disabled).is_retry());
}

#[test]
fn multiple_independent_blockers_split_immediately() {
    let mut input = sample_input();
    input.independent_blockers = 2;
    let resolution = ReviewFeedbackPolicy::evaluate(&input, &ReviewFeedbackLimits::DEFAULT);
    assert_eq!(resolution.action, ReviewFeedbackAction::Split);
    assert_eq!(resolution.reason, ReviewFeedbackReason::MultipleBlockers);
    assert_eq!(resolution.next_status, TaskStatus::Blocked);

    let mut single = sample_input();
    single.independent_blockers = 1;
    assert!(ReviewFeedbackPolicy::evaluate(&single, &ReviewFeedbackLimits::DEFAULT).is_retry());

    let disabled = ReviewFeedbackLimits {
        same_signature_limit: 1,
        max_distinct_attempts: 4,
        multiple_blocker_limit: 0,
    };
    let mut blockers = sample_input();
    blockers.independent_blockers = 5;
    assert!(ReviewFeedbackPolicy::evaluate(&blockers, &disabled).is_retry());
}

#[test]
fn exhausted_agent_budget_blocks_progressing_feedback() {
    let mut input = sample_input();
    input.distinct_signatures = 2;
    input.agent_budget_exhausted = true;
    let resolution = ReviewFeedbackPolicy::evaluate(&input, &ReviewFeedbackLimits::DEFAULT);
    assert_eq!(resolution.action, ReviewFeedbackAction::Block);
    assert_eq!(resolution.reason, ReviewFeedbackReason::AgentBudget);
    assert_eq!(resolution.next_status, TaskStatus::Blocked);
    assert!(resolution.is_block());
}

#[test]
fn configuration_failure_and_budget_block_before_split_rules() {
    let mut input = sample_input();
    input.signature = None;
    input.same_signature_repeat = 0;
    input.distinct_signatures = 0;
    input.independent_blockers = 9;
    input.configuration_failure = true;
    let resolution = ReviewFeedbackPolicy::evaluate(&input, &ReviewFeedbackLimits::DEFAULT);
    assert_eq!(resolution.action, ReviewFeedbackAction::Block);
    assert_eq!(
        resolution.reason,
        ReviewFeedbackReason::ConfigurationFailure
    );
    assert_eq!(resolution.next_status, TaskStatus::Blocked);
    assert_eq!(resolution.signature, None);
    assert_eq!(resolution.same_signature_repeat, 1);
    assert_eq!(resolution.distinct_signatures, 1);
    assert_eq!(resolution.independent_blockers, 9);

    let mut budget = sample_input();
    budget.budget_exhausted = true;
    budget.same_signature_repeat = 10;
    budget.distinct_signatures = 10;
    budget.independent_blockers = 10;
    budget.agent_budget_exhausted = true;
    let resolution = ReviewFeedbackPolicy::evaluate(&budget, &ReviewFeedbackLimits::DEFAULT);
    assert_eq!(resolution.action, ReviewFeedbackAction::Block);
    assert_eq!(resolution.reason, ReviewFeedbackReason::BudgetExhausted);
    assert_eq!(resolution.next_status, TaskStatus::Blocked);
}

#[test]
fn split_rules_take_precedence_over_exhausted_agent_budget() {
    let mut repeated = sample_input();
    repeated.same_signature_repeat = 2;
    repeated.agent_budget_exhausted = true;
    let resolution = ReviewFeedbackPolicy::evaluate(&repeated, &ReviewFeedbackLimits::DEFAULT);
    assert_eq!(resolution.action, ReviewFeedbackAction::Split);
    assert_eq!(resolution.reason, ReviewFeedbackReason::SameSignature);

    let mut blockers = sample_input();
    blockers.independent_blockers = 2;
    blockers.agent_budget_exhausted = true;
    let resolution = ReviewFeedbackPolicy::evaluate(&blockers, &ReviewFeedbackLimits::DEFAULT);
    assert_eq!(resolution.action, ReviewFeedbackAction::Split);
    assert_eq!(resolution.reason, ReviewFeedbackReason::MultipleBlockers);
}

#[test]
fn policy_normalizes_zero_counts_to_one() {
    let mut input = sample_input();
    input.same_signature_repeat = 0;
    input.distinct_signatures = 0;
    let resolution = ReviewFeedbackPolicy::evaluate(&input, &ReviewFeedbackLimits::DEFAULT);
    assert_eq!(resolution.same_signature_repeat, 1);
    assert_eq!(resolution.distinct_signatures, 1);
    assert!(resolution.is_retry());
}

#[test]
fn policy_enforces_invariants_across_input_matrix() {
    let limits = ReviewFeedbackLimits::DEFAULT;
    for repeat in 0..=3 {
        for distinct in 0..=6 {
            for blockers in 0..=3 {
                for flags in 0..=7_u8 {
                    let input = ReviewFeedbackInput {
                        signature: Some("sig".to_owned()),
                        requires_human_evidence: false,
                        prior_recovery_unblocks: 0,
                        same_signature_repeat: repeat,
                        distinct_signatures: distinct,
                        independent_blockers: blockers,
                        agent_budget_exhausted: flags & 1 != 0,
                        budget_exhausted: flags & 2 != 0,
                        configuration_failure: flags & 4 != 0,
                    };
                    let result = ReviewFeedbackPolicy::evaluate(&input, &limits);
                    let normalized_repeat = repeat.max(1);
                    let normalized_distinct = distinct.max(1);

                    match result.action {
                        ReviewFeedbackAction::Retry => {
                            assert_eq!(result.reason, ReviewFeedbackReason::NewFeedback);
                            assert_eq!(result.next_status, TaskStatus::Ready);
                            assert!(!input.configuration_failure);
                            assert!(!input.budget_exhausted);
                            assert!(!input.agent_budget_exhausted);
                            assert!(blockers < 2);
                            assert!(normalized_repeat <= 1);
                            assert!(normalized_distinct <= 12);
                        }
                        ReviewFeedbackAction::Split => {
                            assert_eq!(result.next_status, TaskStatus::Blocked);
                            assert!(!input.configuration_failure);
                            assert!(!input.budget_exhausted);
                            assert!(matches!(
                                result.reason,
                                ReviewFeedbackReason::MultipleBlockers
                                    | ReviewFeedbackReason::SameSignature
                                    | ReviewFeedbackReason::DistinctSignatureLimit
                            ));
                        }
                        ReviewFeedbackAction::Block => {
                            assert_eq!(result.next_status, TaskStatus::Blocked);
                            assert!(matches!(
                                result.reason,
                                ReviewFeedbackReason::ConfigurationFailure
                                    | ReviewFeedbackReason::BudgetExhausted
                                    | ReviewFeedbackReason::AgentBudget
                            ));
                        }
                    }

                    let again = ReviewFeedbackPolicy::evaluate(&input, &limits);
                    assert_eq!(result, again);
                }
            }
        }
    }
}

#[test]
fn progressing_review_extension_is_bounded_and_skips_stalled_or_exhausted_limits() {
    let limits = ReviewFeedbackLimits::DEFAULT;
    assert_eq!(
        atrium_core::progressing_review_extension_max_attempts(3, 3, 1, 1, 0, &limits),
        Some(5)
    );
    assert_eq!(
        atrium_core::progressing_review_extension_max_attempts(4, 4, 1, 2, 0, &limits),
        Some(6)
    );
    // Cap at 24, including partial final step.
    assert_eq!(
        atrium_core::progressing_review_extension_max_attempts(23, 23, 1, 1, 0, &limits),
        Some(24)
    );
    assert_eq!(
        atrium_core::progressing_review_extension_max_attempts(24, 24, 1, 1, 0, &limits),
        None
    );
    // Only exhausted budgets extend.
    assert_eq!(
        atrium_core::progressing_review_extension_max_attempts(2, 3, 1, 1, 0, &limits),
        None
    );
    // Repeated signature, independent blockers and distinct-signature churn stay blocked/split.
    assert_eq!(
        atrium_core::progressing_review_extension_max_attempts(3, 3, 2, 1, 0, &limits),
        None
    );
    assert_eq!(
        atrium_core::progressing_review_extension_max_attempts(3, 3, 1, 1, 2, &limits),
        None
    );
    assert_eq!(
        atrium_core::progressing_review_extension_max_attempts(3, 3, 1, 13, 0, &limits),
        None
    );
    let zero_repeat_limit = ReviewFeedbackLimits {
        same_signature_limit: 0,
        ..limits
    };
    assert_eq!(
        atrium_core::progressing_review_extension_max_attempts(3, 3, 1, 1, 0, &zero_repeat_limit),
        None
    );
}

#[test]
fn review_types_round_trip_through_serde() {
    let evidence = sample_evidence();
    let json = serde_json::to_string(&evidence).expect("serialize evidence");
    let back: ReviewEvidence = serde_json::from_str(&json).expect("deserialize evidence");
    assert_eq!(back, evidence);

    let signature = ReviewFeedbackSignature::compute(&evidence).expect("signature");
    let input = ReviewFeedbackInput {
        signature: Some(signature.clone()),
        same_signature_repeat: 2,
        requires_human_evidence: false,
        prior_recovery_unblocks: 0,
        distinct_signatures: 1,
        independent_blockers: 1,
        agent_budget_exhausted: false,
        budget_exhausted: false,
        configuration_failure: false,
    };
    let json = serde_json::to_string(&input).expect("serialize input");
    let back: ReviewFeedbackInput = serde_json::from_str(&json).expect("deserialize input");
    assert_eq!(back, input);

    let resolution = ReviewFeedbackPolicy::evaluate(&input, &ReviewFeedbackLimits::DEFAULT);
    let json = serde_json::to_string(&resolution).expect("serialize resolution");
    let back: ReviewResolution = serde_json::from_str(&json).expect("deserialize resolution");
    assert_eq!(back, resolution);
    assert!(json.contains("\"same_signature\""));
    assert!(json.contains("\"blocked\""));

    let limits = ReviewFeedbackLimits::DEFAULT;
    assert_eq!(limits, ReviewFeedbackLimits::default());
    let json = serde_json::to_string(&limits).expect("serialize limits");
    let back: ReviewFeedbackLimits = serde_json::from_str(&json).expect("deserialize limits");
    assert_eq!(back, limits);

    let history = ReviewFeedbackHistory::new(vec![signature]);
    let json = serde_json::to_string(&history).expect("serialize history");
    let back: ReviewFeedbackHistory = serde_json::from_str(&json).expect("deserialize history");
    assert_eq!(back, history);

    assert_eq!(
        serde_json::to_string(&ReviewVerdict::Reject).expect("verdict"),
        "\"reject\""
    );
    assert_eq!(
        serde_json::to_string(&ReviewFindingSeverity::Blocker).expect("severity"),
        "\"blocker\""
    );
    assert_eq!(
        serde_json::to_string(&ReviewFeedbackAction::Split).expect("action"),
        "\"split\""
    );
    assert_eq!(
        serde_json::to_string(&ReviewFeedbackReason::NewFeedback).expect("reason"),
        "\"new_feedback\""
    );
}
