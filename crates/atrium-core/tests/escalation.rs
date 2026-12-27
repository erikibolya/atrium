//! AT-S05 pure policy tests: disabled default, one durable transition, repeated feedback,
//! infrastructure failures, unavailable model and insufficient budget.

use atrium_core::{
    ESCALATION_REASON_NEW_HYPOTHESIS, EscalationDecision, EscalationInput, EscalationPolicy,
    EscalationSkipReason, FailureClass, evaluate_escalation,
};
use serde_json::json;

fn enabled_policy() -> EscalationPolicy {
    EscalationPolicy {
        enabled: true,
        model: Some("anthropic/claude-opus-4".to_owned()),
        approved_models: vec!["anthropic/claude-opus-4".to_owned()],
        estimated_cost_micros: 500_000,
    }
}

fn base_input(previous_hypotheses: &[String]) -> EscalationInput<'_> {
    EscalationInput {
        failure_class: FailureClass::TaskAttributable,
        hypothesis: Some("verify: failing parser test in src/parser.rs"),
        previous_hypotheses,
        retry_allowed: true,
        already_escalated: false,
        current_model: None,
        model_available: true,
        capacity_available: true,
        remaining_budget_micros: Some(1_000_000),
    }
}

#[test]
fn disabled_by_default_and_when_policy_block_is_absent() {
    let default_policy = EscalationPolicy::default();
    assert!(!default_policy.enabled);
    let previous = Vec::new();
    assert_eq!(
        evaluate_escalation(&default_policy, &base_input(&previous)),
        EscalationDecision::Skip(EscalationSkipReason::Disabled)
    );

    let parsed = EscalationPolicy::from_settings(&json!({})).expect("settings");
    assert_eq!(parsed, default_policy);
    assert_eq!(
        evaluate_escalation(&parsed, &base_input(&previous)),
        EscalationDecision::Skip(EscalationSkipReason::Disabled)
    );

    let explicit_off = EscalationPolicy::from_settings(&json!({
        "escalation": {
            "enabled": false,
            "model": "anthropic/claude-opus-4",
            "approved_models": ["anthropic/claude-opus-4"],
            "estimated_cost_micros": 500_000
        }
    }))
    .expect("settings");
    assert!(!explicit_off.enabled);
    assert_eq!(
        evaluate_escalation(&explicit_off, &base_input(&previous)),
        EscalationDecision::Skip(EscalationSkipReason::Disabled)
    );
}

#[test]
fn enabled_policy_allows_one_transition_with_reason_model_and_cost() {
    let policy = EscalationPolicy::from_settings(&json!({
        "escalation": {
            "enabled": true,
            "model": "anthropic/claude-opus-4",
            "approved_models": ["anthropic/claude-sonnet-4", "anthropic/claude-opus-4"],
            "estimated_cost_micros": 500_000
        }
    }))
    .expect("settings");
    let previous = Vec::new();
    let decision = evaluate_escalation(&policy, &base_input(&previous));
    let EscalationDecision::Escalate(plan) = decision else {
        panic!("expected escalation, got {decision:?}");
    };
    assert_eq!(plan.reason, ESCALATION_REASON_NEW_HYPOTHESIS);
    assert_eq!(plan.model, "anthropic/claude-opus-4");
    assert_eq!(plan.estimated_cost_micros, 500_000);
    assert_eq!(
        plan.hypothesis,
        "verify: failing parser test in src/parser.rs"
    );

    // Replaying the same decision for a task already marked escalated (for example after a server
    // restart) must not transition again.
    let mut second = base_input(&previous);
    second.already_escalated = true;
    assert_eq!(
        evaluate_escalation(&policy, &second),
        EscalationDecision::Skip(EscalationSkipReason::AlreadyEscalated)
    );
}

#[test]
fn repeated_feedback_or_exhausted_retry_limit_never_escalates() {
    let policy = enabled_policy();
    let previous = vec!["verify: failing parser test in src/parser.rs".to_owned()];
    assert_eq!(
        evaluate_escalation(&policy, &base_input(&previous)),
        EscalationDecision::Skip(EscalationSkipReason::HypothesisRepeated)
    );
    // Formatting/case-only differences are not a genuinely new hypothesis.
    let normalized_previous = vec!["  VERIFY: Failing   Parser Test In SRC/parser.rs  ".to_owned()];
    assert_eq!(
        evaluate_escalation(&policy, &base_input(&normalized_previous)),
        EscalationDecision::Skip(EscalationSkipReason::HypothesisRepeated)
    );

    // Review rejections keep the existing review-feedback gate; escalation never intercepts them.
    let review_input = EscalationInput {
        failure_class: FailureClass::ReviewRejection,
        ..base_input(&[])
    };
    assert_eq!(
        evaluate_escalation(&policy, &review_input),
        EscalationDecision::Skip(EscalationSkipReason::NotSubstantiveFailure)
    );

    let exhausted = EscalationInput {
        retry_allowed: false,
        ..base_input(&[])
    };
    assert_eq!(
        evaluate_escalation(&policy, &exhausted),
        EscalationDecision::Skip(EscalationSkipReason::RetryLimitExhausted)
    );

    let missing = EscalationInput {
        hypothesis: Some("   "),
        ..base_input(&[])
    };
    assert_eq!(
        evaluate_escalation(&policy, &missing),
        EscalationDecision::Skip(EscalationSkipReason::HypothesisMissing)
    );
}

#[test]
fn infrastructure_and_configuration_failures_never_escalate() {
    let policy = enabled_policy();
    let previous = Vec::new();
    for class in [FailureClass::Infrastructure, FailureClass::Configuration] {
        let input = EscalationInput {
            failure_class: class,
            ..base_input(&previous)
        };
        assert_eq!(
            evaluate_escalation(&policy, &input),
            EscalationDecision::Skip(EscalationSkipReason::NotSubstantiveFailure)
        );
    }
}

#[test]
fn unavailable_or_unapproved_model_never_escalates() {
    let previous = Vec::new();
    let unavailable = EscalationInput {
        model_available: false,
        ..base_input(&previous)
    };
    assert_eq!(
        evaluate_escalation(&enabled_policy(), &unavailable),
        EscalationDecision::Skip(EscalationSkipReason::ModelUnavailable)
    );

    let unapproved = EscalationPolicy {
        approved_models: vec!["anthropic/claude-sonnet-4".to_owned()],
        ..enabled_policy()
    };
    assert_eq!(
        evaluate_escalation(&unapproved, &base_input(&previous)),
        EscalationDecision::Skip(EscalationSkipReason::ModelUnavailable)
    );

    let missing_model = EscalationPolicy {
        model: None,
        ..enabled_policy()
    };
    assert_eq!(
        evaluate_escalation(&missing_model, &base_input(&previous)),
        EscalationDecision::Skip(EscalationSkipReason::ModelUnavailable)
    );
}

#[test]
fn capacity_and_remaining_budget_are_required() {
    let policy = enabled_policy();
    let previous = Vec::new();
    let no_capacity = EscalationInput {
        capacity_available: false,
        ..base_input(&previous)
    };
    assert_eq!(
        evaluate_escalation(&policy, &no_capacity),
        EscalationDecision::Skip(EscalationSkipReason::CapacityUnavailable)
    );

    let short_budget = EscalationInput {
        remaining_budget_micros: Some(499_999),
        ..base_input(&previous)
    };
    assert_eq!(
        evaluate_escalation(&policy, &short_budget),
        EscalationDecision::Skip(EscalationSkipReason::BudgetInsufficient)
    );

    let exact_budget = EscalationInput {
        remaining_budget_micros: Some(500_000),
        ..base_input(&previous)
    };
    assert!(evaluate_escalation(&policy, &exact_budget).is_escalate());

    let unlimited = EscalationInput {
        remaining_budget_micros: None,
        ..base_input(&previous)
    };
    assert!(evaluate_escalation(&policy, &unlimited).is_escalate());
}

#[test]
fn malformed_policy_settings_are_rejected() {
    assert!(EscalationPolicy::from_settings(&json!({ "escalation": "on" })).is_err());
    assert!(
        EscalationPolicy::from_settings(&json!({
            "escalation": { "enabled": "yes" }
        }))
        .is_err()
    );
    assert!(
        EscalationPolicy::from_settings(&json!({
            "escalation": { "enabled": true, "approved_models": ["ok", 3] }
        }))
        .is_err()
    );
    assert!(
        EscalationPolicy::from_settings(&json!({
            "escalation": { "enabled": true, "estimated_cost_micros": -1 }
        }))
        .is_err()
    );
}

#[test]
fn zero_or_omitted_estimated_cost_never_bypasses_budget_guard() {
    let previous = Vec::new();
    let zero_cost = EscalationPolicy {
        estimated_cost_micros: 0,
        ..enabled_policy()
    };
    for remaining in [Some(0), Some(1_000_000), None] {
        let input = EscalationInput {
            remaining_budget_micros: remaining,
            ..base_input(&previous)
        };
        assert_eq!(
            evaluate_escalation(&zero_cost, &input),
            EscalationDecision::Skip(EscalationSkipReason::BudgetInsufficient),
            "zero-cost policy must not bypass budget guard with remaining={remaining:?}"
        );
    }

    // Omitting estimated_cost_micros parses as zero and therefore also fails closed.
    let omitted_cost = EscalationPolicy::from_settings(&json!({
        "escalation": {
            "enabled": true,
            "model": "anthropic/claude-opus-4",
            "approved_models": ["anthropic/claude-opus-4"]
        }
    }))
    .expect("settings");
    assert_eq!(omitted_cost.estimated_cost_micros, 0);
    let exhausted = EscalationInput {
        remaining_budget_micros: Some(0),
        ..base_input(&previous)
    };
    assert_eq!(
        evaluate_escalation(&omitted_cost, &exhausted),
        EscalationDecision::Skip(EscalationSkipReason::BudgetInsufficient)
    );
}

#[test]
fn generic_failure_evidence_never_qualifies_as_a_new_hypothesis() {
    let policy = enabled_policy();
    let previous = Vec::new();
    for generic in [
        "",
        "   ",
        "failed",
        "verify failed",
        "Verify command failed with exit code Some(1).",
        "Verify command exited with Some(1).",
        "Worktree left dirty after run.",
        "worktree was dirty at result time",
    ] {
        let input = EscalationInput {
            hypothesis: Some(generic),
            ..base_input(&previous)
        };
        assert_eq!(
            evaluate_escalation(&policy, &input),
            EscalationDecision::Skip(EscalationSkipReason::HypothesisMissing),
            "generic failure evidence must not escalate: {generic:?}"
        );
        assert!(atrium_core::normalize_escalation_hypothesis(generic).is_none());
    }
    assert_eq!(
        atrium_core::normalize_escalation_hypothesis("  Assertion   failed at src/parser.rs:42 "),
        Some("assertion failed at src/parser.rs:42".to_owned())
    );
}

#[test]
fn multiline_generic_verification_output_never_qualifies_as_a_hypothesis() {
    let policy = enabled_policy();
    let previous = Vec::new();
    for generic in [
        "failed\nno details",
        "error\nfailed\nno output",
        "verify failed\nverification failed",
        "Verify command exited with Some(1).\nerror\nno output",
        "generic failure\nunknown error\n",
        "error:\nverification failed",
        "failed\r\nno details\r\n",
    ] {
        assert_eq!(
            atrium_core::normalize_escalation_hypothesis(generic),
            None,
            "multiline generic verification output must not qualify: {generic:?}"
        );
        let input = EscalationInput {
            hypothesis: Some(generic),
            ..base_input(&previous)
        };
        assert_eq!(
            evaluate_escalation(&policy, &input),
            EscalationDecision::Skip(EscalationSkipReason::HypothesisMissing)
        );
    }

    // A substantive diagnostic remains eligible when generic banner lines surround it.
    assert_eq!(
        atrium_core::normalize_escalation_hypothesis(
            "error\nfailed\nassertion failed: dotted keys"
        ),
        Some("assertion failed: dotted keys".to_owned())
    );
}

#[test]
fn progress_only_verification_output_never_qualifies_as_a_hypothesis() {
    let policy = enabled_policy();
    let previous = Vec::new();
    for progress in [
        "Compiling parser v0.1.0\nFinished `test` profile [unoptimized + debuginfo] target(s) in 0.42s\nRunning unittests src/lib.rs (target/debug/deps/parser-abc123)\nrunning 1 test\ntest parser::tests::dotted_keys ... FAILED\n\nfailures:\ntest result: FAILED. 0 passed; 1 failed; 0 ignored",
        "   Compiling core v0.1.0\n    Checking core v0.1.0\n    Finished dev profile in 1.23s\n",
        "Downloading crates ...\nDownloaded foo v1.0.0\nInstalling collected packages: parser\nSuccessfully installed parser",
        "build 123: starting...\nrunning tests...\n50%",
    ] {
        assert_eq!(
            atrium_core::normalize_escalation_hypothesis(progress),
            None,
            "progress-only output must not qualify: {progress:?}"
        );
        let input = EscalationInput {
            hypothesis: Some(progress),
            ..base_input(&previous)
        };
        assert_eq!(
            evaluate_escalation(&policy, &input),
            EscalationDecision::Skip(EscalationSkipReason::HypothesisMissing)
        );
    }
    assert_eq!(
        atrium_core::normalize_escalation_hypothesis(
            "Compiling parser v0.1.0\nFinished test profile in 0.42s\nthread 'parser' panicked at src/parser.rs:42:\nassertion failed: dotted keys"
        ),
        Some(
            "thread 'parser' panicked at src/parser.rs:42: assertion failed: dotted keys"
                .to_owned()
        )
    );
}

#[test]
fn successful_runner_output_does_not_spend_the_only_escalation() {
    for progress in [
        "✓ tests/parser.test.ts (12 tests) 43ms\n[truncated]",
        "\x1b[32m✓\x1b[39m tests/failed login.test.ts (3 tests) 5ms",
        "Test Files  2 passed (2)\nTests  47 passed (47)\nDuration  1.98s",
        "PASS  src/error-handler.test.ts\nTests: 2 passed, 2 total",
        "================= 91 passed in 1.7s =================",
        "Passed! - Failed: 0, Passed: 17, Skipped: 0, Total: 17",
        "ok 4 - reports an error when parsing an invalid input",
        "Build succeeded.\n    0 Warning(s)\n    0 Error(s)",
        "Running tests with parser v3\nready in 35.1s\n[truncated]",
        "Tests: 3 failed, 12 passed\n1 failed, 12 passed in 3.4s",
        "✓ verifies assertion failed on malformed data (2 ms)",
        "✔ handles failure without retrying (2.1ms)",
        "ℹ failure 0\n# failure 0\n# tests 12",
        "test catches failure when token expires ... ok",
        "test_no_error (test_app.Verify.test_no_error) ... ok",
        "tests/test_login.py::test_error[failure case] PASSED [100%]",
        "FAIL tests/parser.test.ts > handles assertion failed output",
        "not ok 2 - expected failure of malformed double quote",
        "No failure detected\n0 failure(s)",
        "All checks passed with no failure",
        "✓\u{fe0f} verifies failure for invalid data",
        "Failure: 0, Passed: 15",
        "Failures: 0, Errors: 0, Skipped: 0",
        "FAILURE: Build failed with an exception.",
    ] {
        assert_eq!(
            atrium_core::normalize_escalation_hypothesis(progress),
            None,
            "{progress:?}"
        );
        assert_eq!(
            evaluate_escalation(
                &enabled_policy(),
                &EscalationInput {
                    hypothesis: Some(progress),
                    ..base_input(&[])
                }
            ),
            EscalationDecision::Skip(EscalationSkipReason::HypothesisMissing)
        );
        let output = format!("{progress}\nAssertionError: expected 42 to equal 7");
        assert_eq!(
            atrium_core::normalize_escalation_hypothesis(&output).as_deref(),
            Some("assertionerror: expected 42 to equal 7")
        );
    }
    for diagnostic in [
        "error[E0308]: mismatched types",
        "src/parser.ts(44,7): error TS2345: Argument of type string is not assignable",
        "Parser.cs(3,10): error CS0103: The name 'token' does not exist",
        "ValueError: unexpected separator",
        "E   assert 'parser' == 'lexer'",
        "assertion failed: dotted keys",
        "failure while parsing a quoted string",
        "failed to parse manifest: missing version",
        "failure: output was not valid JSON",
    ] {
        assert!(
            atrium_core::normalize_escalation_hypothesis(diagnostic).is_some(),
            "{diagnostic:?}"
        );
    }
}

#[test]
fn quiet_test_progress_output_never_qualifies_as_a_hypothesis() {
    let policy = enabled_policy();
    let previous = Vec::new();
    let quiet_prefix = "running 4 tests";
    for (label, progress) in [
        ("dots_and_failure_markers", format!("{quiet_prefix}\n..F.")),
        (
            "full_quiet_run_with_summary",
            format!(
                "{quiet_prefix}\n..F.\nfailures:\ntest result: FAILED. 3 passed; 1 failed; 0 ignored"
            ),
        ),
        (
            "full_quiet_run_with_failure_names",
            format!(
                "{quiet_prefix}\n..F.\n\nfailures:\n\n---- parser::tests::dotted_keys stdout ----\n\nfailures:\n    parser::tests::dotted_keys\n    parser::tests::nested_receipt\n\ntest result: FAILED. 2 passed; 2 failed; 0 ignored"
            ),
        ),
        (
            "quiet_failure_names_without_stdout_details",
            format!(
                "{quiet_prefix}\n..F.\nfailures:\n    parser::tests::dotted_keys\n\ntest result: FAILED. 3 passed; 1 failed; 0 ignored"
            ),
        ),
        (
            "quiet_failure_names_unindented_and_truncated",
            format!("{quiet_prefix}\n..F.\nfailures:\nparser::tests::dotted_keys\n[truncated]"),
        ),
        (
            "quiet_failure_stdout_header_only",
            format!(
                "{quiet_prefix}\n..F.\n\nfailures:\n\n---- parser::tests::dotted_keys stdout ----\n[truncated]"
            ),
        ),
        (
            "quiet_failure_names_after_blank_line",
            format!(
                "{quiet_prefix}\n..F.\n\nfailures:\n\n    parser::tests::dotted_keys\n    parser::tests::nested_receipt\n\ntest result: FAILED. 2 passed; 2 failed; 0 ignored"
            ),
        ),
        (
            "quiet_failure_header_truncated_inside_suffix",
            format!("{quiet_prefix}\n..F.\n\nfailures:\n\n---- parser::tests::dotted_keys std"),
        ),
        ("ignored_marker", format!("{quiet_prefix}\n..i.")),
        ("single_failed_marker", "F".to_owned()),
        (
            "truncated_quiet_progress",
            format!("{quiet_prefix}\n..F.\n[truncated]"),
        ),
        (
            "redaction_truncated_quiet_progress",
            format!("{quiet_prefix}\n..F.\u{2026}[truncated]"),
        ),
    ] {
        assert_eq!(
            atrium_core::normalize_escalation_hypothesis(&progress),
            None,
            "quiet-test progress must not qualify ({label}): {progress:?}"
        );
        let input = EscalationInput {
            hypothesis: Some(&progress),
            ..base_input(&previous)
        };
        assert_eq!(
            evaluate_escalation(&policy, &input),
            EscalationDecision::Skip(EscalationSkipReason::HypothesisMissing),
            "quiet-test progress must skip as hypothesis_missing ({label})"
        );
    }

    // A real diagnostic after quiet progress still qualifies, including when it follows a
    // libtest stdout header and the trailing failure-name list.
    for output in [
        "running 1 test\nF\nthread 'parser_tests' panicked at src/parser.rs:42: assertion failed: dotted keys",
        "running 1 test\nF\n\nfailures:\n\n---- parser_tests stdout ----\nthread 'parser_tests' panicked at src/parser.rs:42: assertion failed: dotted keys\n\nfailures:\n    parser_tests\n\ntest result: FAILED. 0 passed; 1 failed; 0 ignored",
    ] {
        assert_eq!(
            atrium_core::normalize_escalation_hypothesis(output),
            Some(
                "thread 'parser_tests' panicked at src/parser.rs:42: assertion failed: dotted keys"
                    .to_owned()
            ),
            "substantive diagnostic after quiet progress must qualify: {output:?}"
        );
    }
}

#[test]
fn truncated_progress_only_verification_output_never_qualifies_as_a_hypothesis() {
    let policy = enabled_policy();
    let previous = Vec::new();
    let progress = "Compiling parser v0.1.0\nFinished `test` profile in 0.42s\nRunning unittests src/lib.rs\nrunning 1 test\ntest parser::tests::dotted_keys ... FAILED\n\nfailures:\ntest result: FAILED. 0 passed; 1 failed";
    for truncated in [
        format!("{progress}\n[truncated]"),
        format!("{progress}\n\u{2026}[truncated]"),
        format!("{progress}\n...[truncated]\n"),
        "Compiling parser v0.1.0\u{2026}[truncated]".to_owned(),
        "Compiling parser v0.1.0\nFinished `test` profile in 0.42s\n[truncated]".to_owned(),
        "[truncated]".to_owned(),
        "\u{2026}[truncated]".to_owned(),
    ] {
        assert_eq!(
            atrium_core::normalize_escalation_hypothesis(&truncated),
            None,
            "truncated progress-only output must not qualify: {truncated:?}"
        );
        let input = EscalationInput {
            hypothesis: Some(&truncated),
            ..base_input(&previous)
        };
        assert_eq!(
            evaluate_escalation(&policy, &input),
            EscalationDecision::Skip(EscalationSkipReason::HypothesisMissing)
        );
    }

    // A substantive diagnostic remains eligible when followed by a truncation marker, whether the
    // marker is on its own line or appended directly by the output bounder.
    for (truncated, expected) in [
        (
            "thread 'parser_tests' panicked at src/parser.rs:42: assertion failed: dotted keys\n[truncated]",
            "thread 'parser_tests' panicked at src/parser.rs:42: assertion failed: dotted keys",
        ),
        (
            "assertion failed: dotted keys\n\u{2026}[truncated]",
            "assertion failed: dotted keys",
        ),
        (
            "assertion failed: dotted keys\u{2026}[truncated]",
            "assertion failed: dotted keys",
        ),
    ] {
        assert_eq!(
            atrium_core::normalize_escalation_hypothesis(truncated).as_deref(),
            Some(expected),
            "substantive diagnostic must survive truncation marker: {truncated:?}"
        );
        let input = EscalationInput {
            hypothesis: Some(truncated),
            ..base_input(&previous)
        };
        let EscalationDecision::Escalate(plan) = evaluate_escalation(&policy, &input) else {
            panic!("substantive diagnostic with truncation marker must escalate: {truncated:?}");
        };
        assert_eq!(plan.hypothesis, expected);
    }
}

#[test]
fn truncated_test_progress_lines_inside_name_or_status_never_qualify_as_a_hypothesis() {
    let policy = enabled_policy();
    let previous = Vec::new();
    let progress_prefix = "Compiling parser v0.1.0\nFinished `test` profile in 0.42s\nRunning unittests src/lib.rs\nrunning 1 test";
    for (label, truncated) in [
        (
            "worker_marker_inside_test_name",
            format!("{progress_prefix}\ntest parser::tests::dotted_keys_long_na\n[truncated]"),
        ),
        (
            "redaction_marker_inside_test_name",
            format!(
                "{progress_prefix}\ntest parser::tests::dotted_keys_long_na\u{2026}[truncated]"
            ),
        ),
        (
            "worker_marker_inside_status_suffix",
            format!("{progress_prefix}\ntest parser::tests::dotted_keys ... FAI\n[truncated]"),
        ),
        (
            "redaction_marker_inside_status_suffix",
            format!(
                "{progress_prefix}\ntest parser::tests::dotted_keys ... FAI\u{2026}[truncated]"
            ),
        ),
        (
            "worker_marker_between_name_and_status",
            format!("{progress_prefix}\ntest parser::tests::dotted_keys[truncated]"),
        ),
        (
            "redaction_marker_before_status_suffix",
            format!(
                "{progress_prefix}\ntest parser::tests::dotted_keys\u{2026}[truncated] ... FAILED"
            ),
        ),
    ] {
        assert_eq!(
            atrium_core::normalize_escalation_hypothesis(&truncated),
            None,
            "truncated test progress line must not qualify ({label}): {truncated:?}"
        );
        let input = EscalationInput {
            hypothesis: Some(&truncated),
            ..base_input(&previous)
        };
        assert_eq!(
            evaluate_escalation(&policy, &input),
            EscalationDecision::Skip(EscalationSkipReason::HypothesisMissing),
            "truncated test progress line must skip as hypothesis_missing ({label})"
        );
    }

    // Existing substantive diagnostics are preserved, including ones that do not follow the
    // cargo/libtest `test <name> ... <status>` progress shape.
    for (diagnostic, expected) in [
        (
            "test harness panicked at src/parser.rs:42: assertion failed: dotted keys",
            "test harness panicked at src/parser.rs:42: assertion failed: dotted keys",
        ),
        (
            "thread 'parser_tests' panicked at src/parser.rs:42: assertion failed: dotted keys",
            "thread 'parser_tests' panicked at src/parser.rs:42: assertion failed: dotted keys",
        ),
        (
            "assertion failed: dotted keys\u{2026}[truncated]",
            "assertion failed: dotted keys",
        ),
    ] {
        assert_eq!(
            atrium_core::normalize_escalation_hypothesis(diagnostic).as_deref(),
            Some(expected),
            "substantive diagnostic must remain eligible: {diagnostic:?}"
        );
    }
}

#[test]
fn ignored_tests_with_reasons_and_long_running_notices_never_qualify_as_a_hypothesis() {
    let policy = enabled_policy();
    let previous = Vec::new();
    let progress_prefix = "Compiling parser v0.1.0\nFinished `test` profile in 0.42s\nRunning unittests src/lib.rs\nrunning 1 test";
    for (label, output) in [
        (
            "ignored_with_reason",
            format!(
                "{progress_prefix}\ntest parser::tests::slow_parse ... ignored, requires fixture"
            ),
        ),
        (
            "ignored_with_reason_and_worker_truncation",
            format!(
                "{progress_prefix}\ntest parser::tests::slow_parse ... ignored, requires fixture\n[truncated]"
            ),
        ),
        (
            "ignored_with_cut_reason_and_redaction_truncation",
            format!(
                "{progress_prefix}\ntest parser::tests::slow_parse ... ignored, requires fixt\u{2026}[truncated]\n[truncated]"
            ),
        ),
        (
            "long_running_notice",
            format!(
                "{progress_prefix}\ntest parser::tests::slow_parse has been running for over 60 seconds"
            ),
        ),
        (
            "long_running_notice_worker_truncation",
            format!(
                "{progress_prefix}\ntest parser::tests::slow_parse has been running for over 60 seconds\n[truncated]"
            ),
        ),
        (
            "long_running_notice_redaction_truncation",
            format!(
                "{progress_prefix}\ntest parser::tests::slow_parse has been running for over 60 sec\u{2026}[truncated]"
            ),
        ),
        (
            "long_running_notice_cut_mid_phrase",
            format!("{progress_prefix}\ntest parser::tests::slow_parse has been runn\n[truncated]"),
        ),
    ] {
        assert_eq!(
            atrium_core::normalize_escalation_hypothesis(&output),
            None,
            "ignored test reason or long-running notice must not qualify ({label}): {output:?}"
        );
        let input = EscalationInput {
            hypothesis: Some(&output),
            ..base_input(&previous)
        };
        assert_eq!(
            evaluate_escalation(&policy, &input),
            EscalationDecision::Skip(EscalationSkipReason::HypothesisMissing),
            "ignored test reason or long-running notice must skip as hypothesis_missing ({label})"
        );
    }

    for (diagnostic, expected) in [
        (
            "test parser panicked at src/parser.rs:42: assertion failed: dotted keys",
            "test parser panicked at src/parser.rs:42: assertion failed: dotted keys",
        ),
        (
            "test failure: expected dotted keys to parse",
            "test failure: expected dotted keys to parse",
        ),
        (
            "thread 'parser_tests' panicked at src/parser.rs:42: assertion failed: dotted keys\n[truncated]",
            "thread 'parser_tests' panicked at src/parser.rs:42: assertion failed: dotted keys",
        ),
    ] {
        assert_eq!(
            atrium_core::normalize_escalation_hypothesis(diagnostic).as_deref(),
            Some(expected),
            "substantive diagnostic must remain eligible: {diagnostic:?}"
        );
    }
}

#[test]
fn repeated_diagnostics_with_volatile_prefixes_normalize_to_the_same_hypothesis() {
    let expected = "assertion failed: dotted keys";
    for diagnostic in [
        "assertion failed: dotted keys",
        "[2026-12-24T08:00:00Z] assertion failed: dotted keys",
        "[08:00:01.500] assertion failed: dotted keys",
        "2026-12-24 08:00:02 assertion failed: dotted keys",
        "2026-12-24T08:00:03.123Z assertion failed: dotted keys",
        "[pid 4321] assertion failed: dotted keys",
        "pid=4321 assertion failed: dotted keys",
        "attempt 1: assertion failed: dotted keys",
        "[attempt 2] assertion failed: dotted keys",
        "run build-abc123: assertion failed: dotted keys",
        "\u{1b}[31m[2026-12-24T08:00:04Z] assertion failed: dotted keys\u{1b}[0m",
    ] {
        assert_eq!(
            atrium_core::normalize_escalation_hypothesis(diagnostic).as_deref(),
            Some(expected),
            "volatile prefix must normalize away: {diagnostic:?}"
        );
    }

    let policy = enabled_policy();
    let previous = vec![expected.to_owned()];
    let repeated = EscalationInput {
        hypothesis: Some("[2026-12-24T09:59:59Z] assertion failed: dotted keys"),
        previous_hypotheses: &previous,
        ..base_input(&[])
    };
    assert_eq!(
        evaluate_escalation(&policy, &repeated),
        EscalationDecision::Skip(EscalationSkipReason::HypothesisRepeated)
    );

    let changed_diagnostic = EscalationInput {
        hypothesis: Some(
            "[2026-12-24T09:59:59Z] assertion failed: dotted keys\nFinished test profile in 9.99s",
        ),
        previous_hypotheses: &previous,
        ..base_input(&[])
    };
    assert_eq!(
        evaluate_escalation(&policy, &changed_diagnostic),
        EscalationDecision::Skip(EscalationSkipReason::HypothesisRepeated)
    );
}

#[test]
fn repeated_rust_panic_output_with_changing_thread_ids_normalizes_to_the_same_hypothesis() {
    let first = "thread 'parser_tests' (3593979) panicked at src/parser.rs:42:5:\nassertion failed: dotted keys\nnote: run with `RUST_BACKTRACE=1` environment variable to display a backtrace";
    let second = "thread 'parser_tests' (87123) panicked at src/parser.rs:42:5:\nassertion failed: dotted keys\nnote: run with `RUST_BACKTRACE=1` environment variable to display a backtrace";
    let normalized_first =
        atrium_core::normalize_escalation_hypothesis(first).expect("panic diagnostic must qualify");
    let normalized_second = atrium_core::normalize_escalation_hypothesis(second)
        .expect("panic diagnostic with another thread id must qualify");
    assert_eq!(normalized_first, normalized_second);
    assert_eq!(
        normalized_first,
        "thread 'parser_tests' panicked at src/parser.rs:42:5: assertion failed: dotted keys note: run with `rust_backtrace=1` environment variable to display a backtrace"
    );

    let policy = enabled_policy();
    let previous = vec![normalized_first];
    let repeated = EscalationInput {
        hypothesis: Some(second),
        previous_hypotheses: &previous,
        ..base_input(&[])
    };
    assert_eq!(
        evaluate_escalation(&policy, &repeated),
        EscalationDecision::Skip(EscalationSkipReason::HypothesisRepeated)
    );

    // The repeated-panic skip leaves the task's single available transition unused.
    let new_panic = EscalationInput {
        hypothesis: Some(
            "thread 'parser_tests' (99123) panicked at src/lexer.rs:17:9:\nassertion failed: unknown token",
        ),
        previous_hypotheses: &previous,
        ..base_input(&[])
    };
    assert!(evaluate_escalation(&policy, &new_panic).is_escalate());
}

#[test]
fn approved_target_identical_to_current_implementation_model_never_escalates() {
    let policy = EscalationPolicy::from_settings(&json!({
        "escalation": {
            "enabled": true,
            "model": "deepseek/deepseek-flash",
            "approved_models": ["deepseek/deepseek-flash"],
            "estimated_cost_micros": 500_000
        }
    }))
    .expect("settings");
    let same = EscalationInput {
        current_model: Some("deepseek/deepseek-flash"),
        ..base_input(&[])
    };
    assert_eq!(
        evaluate_escalation(&policy, &same),
        EscalationDecision::Skip(EscalationSkipReason::ModelUnavailable)
    );

    // The skip does not consume the transition: a later genuinely stronger approved target can
    // still escalate once, and the already-escalated guard still blocks every later attempt.
    let stronger = EscalationPolicy::from_settings(&json!({
        "escalation": {
            "enabled": true,
            "model": "anthropic/claude-opus-4",
            "approved_models": ["anthropic/claude-opus-4"],
            "estimated_cost_micros": 500_000
        }
    }))
    .expect("settings");
    let different = EscalationInput {
        current_model: Some("deepseek/deepseek-flash"),
        ..base_input(&[])
    };
    assert!(evaluate_escalation(&stronger, &different).is_escalate());
    let consumed = EscalationInput {
        current_model: Some("deepseek/deepseek-flash"),
        already_escalated: true,
        ..base_input(&[])
    };
    assert_eq!(
        evaluate_escalation(&stronger, &consumed),
        EscalationDecision::Skip(EscalationSkipReason::AlreadyEscalated)
    );
}

#[test]
fn credential_bearing_escalation_models_are_rejected_without_echo() {
    let secret_cases = [
        "https://alice:hunter2@models.example.test/openai/gpt",
        "openai/gpt-6.3-astra?api_key=TEST_ATS05_CREDENTIAL",
        "openai/gpt-6.3-astra%3Fapi_key%3DTEST_ATS05_CREDENTIAL",
        "openai/sk-1234567890abcdefghijklmnopqrstuv",
    ];
    for secret in secret_cases {
        let target = EscalationPolicy::from_settings(&json!({
            "escalation": {
                "enabled": true,
                "model": secret,
                "approved_models": [secret],
                "estimated_cost_micros": 500_000
            }
        }))
        .expect_err("credential-bearing target model must be rejected");
        let diagnostics = format!("{target:?} {target}");
        assert!(!diagnostics.contains(secret));
        assert!(!diagnostics.contains("hunter2"));
        assert!(!diagnostics.contains("TEST_ATS05_CREDENTIAL"));
        assert!(!diagnostics.contains("sk-1234567890"));

        let approved = EscalationPolicy::from_settings(&json!({
            "escalation": {
                "enabled": true,
                "model": "anthropic/claude-opus-4",
                "approved_models": [secret],
                "estimated_cost_micros": 500_000
            }
        }))
        .expect_err("credential-bearing approved model must be rejected");
        let diagnostics = format!("{approved:?} {approved}");
        assert!(!diagnostics.contains(secret));
    }
    for malformed in [
        "missing-provider",
        "anthropic/",
        "/claude",
        "anthropic/claude opus",
        "anthropic/claude#high#extra",
        "anthropic/claude%2Fopus",
    ] {
        assert!(
            EscalationPolicy::from_settings(&json!({
                "escalation": {
                    "enabled": true,
                    "model": malformed,
                    "approved_models": [malformed],
                    "estimated_cost_micros": 500_000
                }
            }))
            .is_err(),
            "malformed model must be rejected: {malformed}"
        );
    }
}

#[test]
fn omitted_target_model_never_falls_back_to_approved_list_or_worker_default() {
    let previous = Vec::new();
    let omitted_model = EscalationPolicy::from_settings(&json!({
        "escalation": {
            "enabled": true,
            "approved_models": ["anthropic/claude-opus-4"],
            "estimated_cost_micros": 500_000
        }
    }))
    .expect("settings");
    assert_eq!(omitted_model.model, None);
    assert!(!omitted_model.target_model_approved());
    assert_eq!(
        evaluate_escalation(&omitted_model, &base_input(&previous)),
        EscalationDecision::Skip(EscalationSkipReason::ModelUnavailable)
    );
}
