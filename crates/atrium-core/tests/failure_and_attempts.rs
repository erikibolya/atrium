//! Pure unit tests for `atrium-core` (failure and attempts).

use atrium_core::{
    AttemptBudget, AttemptError, BlockReason, DEFAULT_MAX_ATTEMPTS,
    DEFAULT_MAX_INFRASTRUCTURE_ATTEMPTS, FailureAction, FailureClass, FailureReason,
    FailureResolution, RepeatedFailureGate, RunFailureClassifier, TaskStatus,
    agent_error_failure_reason, classify_failure, configuration_agent_error_code,
    contains_msb_lock_marker, is_configuration_agent_error_code, is_infrastructure,
    is_provider_auth_error, is_task_attributable_failure,
};

const ALL_REASONS: [FailureReason; 21] = [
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
    FailureReason::VerifyFailed,
    FailureReason::VerificationUnavailable,
    FailureReason::VerifyDirtyTree,
    FailureReason::EmptyDiff,
    FailureReason::OpencodeFailed,
    FailureReason::Unexpected,
    FailureReason::ReviewRejected,
    FailureReason::ConfigurationFailed,
    FailureReason::ReviewerConfigFailed,
    FailureReason::BudgetExhausted,
    FailureReason::AuditReportInvalid,
];

fn reason_class(reason: FailureReason) -> FailureClass {
    use FailureClass::{Configuration, Infrastructure, ReviewRejection, TaskAttributable};
    match reason {
        FailureReason::WorkerOffline
        | FailureReason::OpencodeOffline
        | FailureReason::WorktreeFailed
        | FailureReason::Timeout
        | FailureReason::LeaseExpired
        | FailureReason::LeaseLost
        | FailureReason::SandboxUnavailable
        | FailureReason::RendererEnvironmentFailed
        | FailureReason::ArtifactIoFailed
        | FailureReason::Infrastructure
        | FailureReason::VerificationUnavailable => Infrastructure,
        FailureReason::VerifyFailed
        | FailureReason::VerifyDirtyTree
        | FailureReason::EmptyDiff
        | FailureReason::OpencodeFailed
        | FailureReason::Unexpected => TaskAttributable,
        FailureReason::ReviewRejected => ReviewRejection,
        FailureReason::ConfigurationFailed
        | FailureReason::ReviewerConfigFailed
        | FailureReason::BudgetExhausted
        | FailureReason::AuditReportInvalid => Configuration,
    }
}

#[test]
fn every_failure_reason_maps_to_the_expected_class() {
    for reason in ALL_REASONS {
        let expected = reason_class(reason);
        assert_eq!(reason.class(), expected, "{reason}");
        assert_eq!(classify_failure(reason, None), expected, "{reason}");
        assert_eq!(
            is_infrastructure(reason, None),
            expected.is_infrastructure()
        );
        assert_eq!(
            is_task_attributable_failure(reason, None),
            expected.counts_toward_failure_streak()
        );
        assert_eq!(RunFailureClassifier::classify(reason, None), expected);
        assert_eq!(
            RunFailureClassifier::is_infrastructure(reason, None),
            expected.is_infrastructure()
        );
        assert_eq!(
            RunFailureClassifier::is_task_attributable(reason, None),
            expected.counts_toward_failure_streak()
        );
    }
}

#[test]
fn failure_classes_describe_streak_and_attempt_rules() {
    assert!(FailureClass::Infrastructure.is_infrastructure());
    assert!(!FailureClass::Infrastructure.counts_toward_failure_streak());
    assert!(!FailureClass::Infrastructure.consumes_agent_attempt());

    for class in [
        FailureClass::TaskAttributable,
        FailureClass::ReviewRejection,
    ] {
        assert!(!class.is_infrastructure());
        assert!(class.consumes_agent_attempt());
        assert_eq!(class.to_string(), class.as_str());
    }
    assert!(FailureClass::TaskAttributable.counts_toward_failure_streak());
    assert!(
        !FailureClass::ReviewRejection.counts_toward_failure_streak(),
        "routine review iterations must not stop the project loop"
    );
    // Configuration failures block for a human: they never consume an agent attempt and never
    // advance the repeated task-failure gate.
    assert!(!FailureClass::Configuration.is_infrastructure());
    assert!(!FailureClass::Configuration.counts_toward_failure_streak());
    assert!(!FailureClass::Configuration.consumes_agent_attempt());
    assert!(FailureClass::TaskAttributable.is_task_attributable());
    assert!(!FailureClass::ReviewRejection.is_task_attributable());
    assert!(FailureClass::ReviewRejection.is_review_rejection());
    assert!(FailureClass::Configuration.is_configuration());
    assert_eq!(FailureClass::TaskAttributable.as_str(), "task_attributable");
}

#[test]
fn failure_reason_wire_names_round_trip() {
    for reason in ALL_REASONS {
        let name = reason.as_str();
        assert_eq!(reason.to_string(), name);
        let json = serde_json::to_string(&reason).expect("serialize failure reason");
        assert_eq!(json, format!("\"{name}\""));
        let back: FailureReason = serde_json::from_str(&json).expect("deserialize reason");
        assert_eq!(back, reason);
    }
    let classes = [
        (FailureClass::Infrastructure, "infrastructure"),
        (FailureClass::TaskAttributable, "task_attributable"),
        (FailureClass::ReviewRejection, "review_rejection"),
        (FailureClass::Configuration, "configuration"),
    ];
    for (class, name) in classes {
        let json = serde_json::to_string(&class).expect("serialize failure class");
        assert_eq!(json, format!("\"{name}\""));
        let back: FailureClass = serde_json::from_str(&json).expect("deserialize class");
        assert_eq!(back, class);
    }
}

#[test]
fn lock_marker_detection_is_case_insensitive_and_marker_specific() {
    assert!(contains_msb_lock_marker("error MSB3026: Could not copy"));
    assert!(contains_msb_lock_marker("warning msb3026"));
    assert!(contains_msb_lock_marker("error MsB3027: file locked"));
    assert!(contains_msb_lock_marker("prefix-msb3027-suffix"));
    assert!(RunFailureClassifier::contains_lock_marker("ERROR mSb3026"));
    assert!(atrium_core::MSB3026.eq_ignore_ascii_case("msb3026"));
    assert!(atrium_core::MSB3027.eq_ignore_ascii_case("msb3027"));

    assert!(!contains_msb_lock_marker(""));
    assert!(!contains_msb_lock_marker("MSB3025"));
    assert!(!contains_msb_lock_marker(
        "verify failed: test assertion failed"
    ));
    assert!(!contains_msb_lock_marker("MSB 3026"));
    assert!(!contains_msb_lock_marker("msb302"));
}

#[test]
fn disk_full_diagnostics_refund_verification_without_masking_review_or_assertions() {
    for diagnostic in [
        "error: failed to write metadata: No space left on device (os error 28)",
        "error: failed to build archive: There is not enough space on the disk. (os error 112)",
        "npm ERR! code ENOSPC",
        "rustc-LLVM ERROR: IO failure on output stream: No space left on device",
    ] {
        assert!(
            is_infrastructure(FailureReason::VerifyFailed, Some(diagnostic)),
            "{diagnostic}"
        );
        assert!(!is_infrastructure(
            FailureReason::ReviewRejected,
            Some(diagnostic)
        ));
    }
    for ordinary in ["expected ENOSPC", "No space left on device", "os error 112"] {
        assert!(is_task_attributable_failure(
            FailureReason::VerifyFailed,
            Some(ordinary)
        ));
    }
}

#[test]
fn postgres_shared_memory_exhaustion_refunds_only_failed_verification() {
    let message = r#"database migration failed: could not resize shared memory segment "/PostgreSQL.123" to 33554432 bytes: No space left on device"#;
    assert!(is_infrastructure(
        FailureReason::VerifyFailed,
        Some(message)
    ));
    assert!(!is_infrastructure(
        FailureReason::ReviewRejected,
        Some(message)
    ));
    for ordinary in [
        "assertion failed: No space left on device",
        "could not resize shared memory segment: invalid argument",
        "could not resize shared memory segment \"/PostgreSQL.123\"\nNo space left on device",
    ] {
        assert!(is_task_attributable_failure(
            FailureReason::VerifyFailed,
            Some(ordinary)
        ));
    }
}

#[test]
fn verify_failed_with_lock_feedback_is_reclassified_as_infrastructure() {
    for feedback in [
        "error MSB3026: Could not copy \"obj\\x.dll\"",
        "warning msb3026: retrying",
        "ERROR MSB3027: locked by testhost",
        "MsB3027",
    ] {
        assert_eq!(
            classify_failure(FailureReason::VerifyFailed, Some(feedback)),
            FailureClass::Infrastructure,
            "{feedback}"
        );
        assert!(is_infrastructure(
            FailureReason::VerifyFailed,
            Some(feedback)
        ));
        assert!(!is_task_attributable_failure(
            FailureReason::VerifyFailed,
            Some(feedback)
        ));
    }

    assert_eq!(
        classify_failure(FailureReason::VerifyFailed, Some("test assertion failed")),
        FailureClass::TaskAttributable
    );
    assert_eq!(
        classify_failure(FailureReason::VerifyFailed, None),
        FailureClass::TaskAttributable
    );
    // Only legacy VerifyFailed rows are reclassified by feedback text.
    assert_eq!(
        classify_failure(FailureReason::OpencodeFailed, Some("error MSB3026")),
        FailureClass::TaskAttributable
    );
    assert_eq!(
        classify_failure(FailureReason::SandboxUnavailable, Some("MSB3027")),
        FailureClass::Infrastructure
    );
    assert_eq!(
        classify_failure(FailureReason::ConfigurationFailed, Some("MSB3026")),
        FailureClass::Configuration
    );
}

#[test]
fn missing_project_inputs_spend_the_verify_attempt_and_count_toward_the_gate() {
    let claimed = AttemptBudget::new(1, 3).claim().expect("last attempt");
    for output in [
        "error: couldn't read `src/template.html`: No such file or directory (os error 2)",
        "error: failed to read `crates/foo/Cargo.toml`\n\nCaused by:\n  No such file or directory (os error 2)",
        "tests/publish.sh: fixture not found",
        "assertion failed: exit code 1270",
        r#"{"exit_code":1271}"#,
    ] {
        assert!(
            !RunFailureClassifier::contains_missing_toolchain_marker(output),
            "{output}"
        );
        let reason = FailureReason::VerifyFailed;
        let result = claimed.apply_failure(reason, Some(output));
        assert_eq!(result.failure_class, FailureClass::TaskAttributable);
        assert_eq!(result.budget, claimed);
        assert_eq!(result.block_reason, Some(BlockReason::MaxAttempts));
        assert!(
            RepeatedFailureGate::new(1)
                .observe(reason, Some(output))
                .is_tripped()
        );
    }
}

#[test]
fn missing_executable_diagnostics_preserve_the_agent_attempt() {
    for output in [
        "error: could not execute process `rustc -vV` (never executed)\n\nCaused by:\n  No such file or directory (os error 2)",
        "/bin/sh: cargo: not found",
        r#"{"exit_code":  127,"stage":"verify"}"#,
    ] {
        assert!(
            RunFailureClassifier::contains_missing_toolchain_marker(output),
            "{output}"
        );
        let claimed = AttemptBudget::new(1, 3).claim().expect("last attempt");
        let result = claimed.apply_failure(FailureReason::VerifyFailed, Some(output));
        assert_eq!(result.next_status, TaskStatus::Ready);
        assert_eq!(result.budget.agent_attempts, 0);
        assert_eq!(result.budget.infrastructure_attempts, 1);
    }
}

#[test]
fn verify_failed_with_missing_toolchain_marker_is_reclassified_as_infrastructure() {
    for feedback in [
        "Verify command failed with exit code Some(127).",
        "{\"exit_code\":127,\"stage\":\"verify\"}",
        "bash: line 1: cargo: command not found",
        "sh: 1: dotnet: not found",
        "'dotnet' is not recognized as an internal or external command, operable program or batch file.",
        "exit status 127",
    ] {
        assert_eq!(
            classify_failure(FailureReason::VerifyFailed, Some(feedback)),
            FailureClass::Infrastructure,
            "{feedback}"
        );
        assert!(is_infrastructure(
            FailureReason::VerifyFailed,
            Some(feedback)
        ));
        assert!(!is_task_attributable_failure(
            FailureReason::VerifyFailed,
            Some(feedback)
        ));
    }
    assert!(!atrium_core::contains_missing_toolchain_marker(
        "assertion failed: expected 200, got 404"
    ));
    assert_eq!(
        classify_failure(
            FailureReason::VerifyFailed,
            Some("assertion failed: expected 200, got 404")
        ),
        FailureClass::TaskAttributable
    );
    // Only legacy VerifyFailed rows are reclassified by feedback text.
    assert_eq!(
        classify_failure(
            FailureReason::ConfigurationFailed,
            Some("exit code Some(127)")
        ),
        FailureClass::Configuration
    );
}

#[test]
fn verification_unavailable_is_infrastructure_and_legacy_marker_is_reclassified() {
    for output in [
        "ATRIUM_VERIFY_UNAVAILABLE: verifier socket missing",
        "  ATRIUM_VERIFY_UNAVAILABLE: check service unavailable\n",
    ] {
        assert!(atrium_core::contains_verify_unavailable_marker(output));
        assert!(atrium_core::is_verify_unavailable(None, output));
        assert_eq!(
            classify_failure(FailureReason::VerifyFailed, Some(output)),
            FailureClass::Infrastructure
        );
        assert!(!is_task_attributable_failure(
            FailureReason::VerifyFailed,
            Some(output)
        ));
    }
    assert!(atrium_core::is_verify_unavailable(Some(75), ""));
    assert!(!atrium_core::is_verify_unavailable(Some(1), "echo test"));
    assert!(!atrium_core::contains_verify_unavailable_marker(
        "assertion failed: text contains ATRIUM_VERIFY_UNAVAILABLE: not a marker"
    ));
    assert_eq!(
        classify_failure(FailureReason::VerifyFailed, Some("assertion failed")),
        FailureClass::TaskAttributable
    );

    let claimed = AttemptBudget::new(1, 4).claim().expect("last attempt");
    let result = claimed.apply_failure(FailureReason::VerificationUnavailable, None);
    assert_eq!(result.failure_class, FailureClass::Infrastructure);
    assert_eq!(result.next_status, TaskStatus::Ready);
    assert_eq!(result.budget.agent_attempts, 0);
    assert_eq!(result.budget.infrastructure_attempts, 1);
    assert!(
        !RepeatedFailureGate::new(1)
            .observe(FailureReason::VerificationUnavailable, None)
            .is_tripped()
    );
    assert_eq!(
        atrium_core::verification_unavailable_retry_delay_ms(1),
        atrium_core::VERIFICATION_UNAVAILABLE_RETRY_BASE_MS
    );
    assert_eq!(
        atrium_core::verification_unavailable_retry_delay_ms(2),
        2 * atrium_core::VERIFICATION_UNAVAILABLE_RETRY_BASE_MS
    );
    assert_eq!(
        atrium_core::verification_unavailable_retry_delay_ms(99),
        atrium_core::VERIFICATION_UNAVAILABLE_RETRY_MAX_MS
    );
}

#[test]
fn attempt_budget_defaults_and_exhaustion() {
    let budget = AttemptBudget::default();
    assert_eq!(budget.agent_attempts, 0);
    assert_eq!(budget.max_attempts, DEFAULT_MAX_ATTEMPTS);
    assert_eq!(budget.infrastructure_attempts, 0);
    assert_eq!(
        budget.max_infrastructure_attempts,
        DEFAULT_MAX_INFRASTRUCTURE_ATTEMPTS
    );
    assert!(!budget.is_agent_budget_exhausted());
    assert!(!budget.is_infrastructure_budget_exhausted());
    assert_eq!(budget.remaining_agent_attempts(), DEFAULT_MAX_ATTEMPTS);
    assert_eq!(
        AttemptBudget::normalize_max_attempts(0),
        DEFAULT_MAX_ATTEMPTS
    );
    assert_eq!(AttemptBudget::normalize_max_attempts(7), 7);

    let zero_max = AttemptBudget {
        agent_attempts: 0,
        max_attempts: 0,
        infrastructure_attempts: 0,
        max_infrastructure_attempts: 0,
    };
    assert!(zero_max.is_agent_budget_exhausted());
    assert_eq!(zero_max.remaining_agent_attempts(), 0);
    assert_eq!(zero_max.effective_max_infrastructure_attempts(), 1);
    assert!(!zero_max.is_infrastructure_budget_exhausted());
    assert_eq!(
        zero_max.claim(),
        Err(AttemptError::AgentBudgetExhausted {
            attempts: 0,
            max_attempts: 0,
        })
    );
}

#[test]
fn claim_spends_agent_attempt_and_refunds_restore_it() {
    let mut budget = AttemptBudget::new(2, 3);
    assert_eq!(budget.claim().expect("first claim").agent_attempts, 1);
    budget = budget.claim().expect("first claim");
    assert_eq!(budget.remaining_agent_attempts(), 1);

    let refunded = budget.refund_agent_attempt();
    assert_eq!(refunded.agent_attempts, 0);
    assert_eq!(refunded.remaining_agent_attempts(), 2);
    assert_eq!(
        AttemptBudget::default()
            .refund_agent_attempt()
            .agent_attempts,
        0
    );

    budget = budget.claim().expect("second claim");
    assert_eq!(budget.agent_attempts, 2);
    assert!(budget.is_agent_budget_exhausted());
    assert_eq!(
        budget.claim(),
        Err(AttemptError::AgentBudgetExhausted {
            attempts: 2,
            max_attempts: 2,
        })
    );
    assert_eq!(
        budget.claim().expect_err("exhausted").to_string(),
        "agent attempt budget exhausted (2 of 2)"
    );

    let recorded = refunded.record_infrastructure_failure();
    assert_eq!(recorded.infrastructure_attempts, 1);
    assert_eq!(recorded.agent_attempts, 0);
}

#[test]
fn infrastructure_failure_refunds_agent_attempt_and_uses_infra_budget() {
    let limits = AttemptBudget::new(3, 3);
    let claimed = limits.claim().expect("claim");
    assert_eq!(claimed.agent_attempts, 1);

    let first = claimed.apply_failure(FailureReason::WorkerOffline, None);
    assert_eq!(first.action, FailureAction::Retry);
    assert_eq!(first.next_status, TaskStatus::Ready);
    assert_eq!(first.block_reason, None);
    assert_eq!(first.failure_class, FailureClass::Infrastructure);
    assert_eq!(first.budget.agent_attempts, 0);
    assert_eq!(first.budget.infrastructure_attempts, 1);
    assert!(first.is_retry());
    assert!(!first.is_blocked());

    let second = first
        .budget
        .apply_failure(FailureReason::Timeout, Some("timed out"));
    assert_eq!(second.action, FailureAction::Retry);
    assert_eq!(second.budget.agent_attempts, 0);
    assert_eq!(second.budget.infrastructure_attempts, 2);

    let third = second.budget.apply_failure(FailureReason::LeaseLost, None);
    assert_eq!(third.action, FailureAction::Block);
    assert_eq!(third.next_status, TaskStatus::Blocked);
    assert_eq!(
        third.block_reason,
        Some(BlockReason::InfrastructureExhausted)
    );
    assert_eq!(third.budget.agent_attempts, 0);
    assert_eq!(third.budget.infrastructure_attempts, 3);
    assert!(third.is_blocked());
}

#[test]
fn every_infrastructure_reason_never_consumes_agent_attempts() {
    for reason in ALL_REASONS {
        if !reason_class(reason).is_infrastructure() {
            continue;
        }
        let claimed = AttemptBudget::new(3, 5).claim().expect("claim");
        let resolved = claimed.apply_failure(reason, None);
        assert!(resolved.is_retry(), "{reason}");
        assert_eq!(resolved.next_status, TaskStatus::Ready);
        assert_eq!(resolved.budget.agent_attempts, 0, "{reason}");
        assert_eq!(resolved.budget.infrastructure_attempts, 1, "{reason}");
        assert_eq!(resolved.failure_class, FailureClass::Infrastructure);
    }
}

#[test]
fn lock_feedback_on_verify_failure_uses_infrastructure_budget() {
    let claimed = AttemptBudget::new(1, 2).claim().expect("claim");
    let resolved = claimed.apply_failure(
        FailureReason::VerifyFailed,
        Some("error msb3026: Could not copy \"bin\\x.dll\""),
    );
    assert!(resolved.is_retry());
    assert_eq!(resolved.failure_class, FailureClass::Infrastructure);
    assert_eq!(resolved.budget.agent_attempts, 0);
    assert_eq!(resolved.budget.infrastructure_attempts, 1);
}

#[test]
fn zero_infrastructure_limit_blocks_on_first_infrastructure_failure() {
    let claimed = AttemptBudget::new(3, 0).claim().expect("claim");
    let resolved = claimed.apply_failure(FailureReason::WorktreeFailed, None);
    assert_eq!(resolved.action, FailureAction::Block);
    assert_eq!(
        resolved.block_reason,
        Some(BlockReason::InfrastructureExhausted)
    );
    assert_eq!(resolved.budget.agent_attempts, 0);
    assert_eq!(resolved.budget.infrastructure_attempts, 1);
}

#[test]
fn task_attributable_failure_keeps_attempt_and_blocks_at_max() {
    let budget = AttemptBudget::new(2, 5);
    let first_claim = budget.claim().expect("claim 1");
    let first = first_claim.apply_failure(FailureReason::VerifyFailed, Some("test failed"));
    assert_eq!(first.action, FailureAction::Retry);
    assert_eq!(first.next_status, TaskStatus::Ready);
    assert_eq!(first.block_reason, None);
    assert_eq!(first.failure_class, FailureClass::TaskAttributable);
    assert_eq!(first.budget.agent_attempts, 1);
    assert_eq!(first.budget.infrastructure_attempts, 0);

    let second_claim = first.budget.claim().expect("claim 2");
    assert_eq!(second_claim.agent_attempts, 2);
    let second = second_claim.apply_failure(FailureReason::OpencodeFailed, None);
    assert_eq!(second.action, FailureAction::Block);
    assert_eq!(second.next_status, TaskStatus::Blocked);
    assert_eq!(second.block_reason, Some(BlockReason::MaxAttempts));
    assert_eq!(second.budget.agent_attempts, 2);
    assert_eq!(second.failure_class, FailureClass::TaskAttributable);
}

#[test]
fn review_rejection_returns_ready_until_attempt_budget_exhausted() {
    let one_attempt = AttemptBudget::new(1, 5).claim().expect("claim");
    let resolved = one_attempt.apply_failure(FailureReason::ReviewRejected, None);
    assert_eq!(resolved.action, FailureAction::Block);
    assert_eq!(resolved.block_reason, Some(BlockReason::MaxAttempts));
    assert_eq!(resolved.failure_class, FailureClass::ReviewRejection);
    assert_eq!(resolved.budget.agent_attempts, 1);

    let two_attempts = AttemptBudget::new(2, 5).claim().expect("claim");
    let resolved = two_attempts.apply_failure(FailureReason::ReviewRejected, None);
    assert_eq!(resolved.action, FailureAction::Retry);
    assert_eq!(resolved.next_status, TaskStatus::Ready);
    assert_eq!(resolved.failure_class, FailureClass::ReviewRejection);
    assert_eq!(resolved.budget.agent_attempts, 1);
}

#[test]
fn configuration_and_budget_failures_refund_only_the_current_claim() {
    let prior = AttemptBudget::new(5, 5)
        .claim()
        .expect("previous attempt")
        .record_infrastructure_failure();
    let claimed = prior.claim().expect("current claim");

    let config = claimed.apply_failure(FailureReason::ConfigurationFailed, None);
    assert_eq!(config.action, FailureAction::Block);
    assert_eq!(config.next_status, TaskStatus::Blocked);
    assert_eq!(config.block_reason, Some(BlockReason::ConfigurationFailure));
    assert_eq!(config.failure_class, FailureClass::Configuration);
    assert_eq!(config.budget, prior);

    let reviewer = claimed.apply_failure(FailureReason::ReviewerConfigFailed, None);
    assert_eq!(reviewer.budget, prior);
    assert_eq!(
        reviewer.block_reason,
        Some(BlockReason::ConfigurationFailure)
    );

    let audit = claimed.apply_failure(FailureReason::AuditReportInvalid, None);
    assert_eq!(audit.budget, prior);
    assert_eq!(audit.block_reason, Some(BlockReason::ConfigurationFailure));

    let budget = claimed.apply_failure(FailureReason::BudgetExhausted, None);
    assert_eq!(budget.action, FailureAction::Block);
    assert_eq!(budget.block_reason, Some(BlockReason::BudgetExhausted));
    assert_eq!(budget.failure_class, FailureClass::Configuration);
    assert_eq!(budget.budget, prior);
}

#[test]
fn failure_resolution_and_budget_round_trip_through_serde() {
    let resolution = AttemptBudget::new(3, 2)
        .claim()
        .expect("claim")
        .apply_failure(FailureReason::Timeout, None);
    let json = serde_json::to_string(&resolution).expect("serialize resolution");
    let back: FailureResolution = serde_json::from_str(&json).expect("deserialize resolution");
    assert_eq!(back, resolution);

    let budget = AttemptBudget::new(4, 2);
    let json = serde_json::to_string(&budget).expect("serialize budget");
    let back: AttemptBudget = serde_json::from_str(&json).expect("deserialize budget");
    assert_eq!(back, budget);

    assert_eq!(
        serde_json::to_string(&FailureAction::Retry).expect("action"),
        "\"retry\""
    );
    assert_eq!(
        serde_json::to_string(&BlockReason::InfrastructureExhausted).expect("reason"),
        "\"infrastructure_exhausted\""
    );
}

#[test]
fn repeated_failure_gate_excludes_infrastructure_failures() {
    let mut gate = RepeatedFailureGate::new(2);
    assert!(!gate.is_tripped());

    for reason in ALL_REASONS {
        if !reason_class(reason).is_infrastructure() {
            continue;
        }
        gate = gate.observe(reason, None);
        assert_eq!(gate.consecutive_task_failures, 0, "{reason}");
        assert!(!gate.is_tripped(), "{reason}");
    }

    gate = gate.observe(FailureReason::VerifyFailed, Some("warning MSB3026: locked"));
    gate = gate.observe(FailureReason::VerifyFailed, Some("error msb3027: locked"));
    assert_eq!(gate.consecutive_task_failures, 0);
    assert!(!gate.is_tripped());

    gate = gate.observe(FailureReason::VerifyFailed, Some("assertion failed"));
    assert_eq!(gate.consecutive_task_failures, 1);
    assert!(!gate.is_tripped());
    gate = gate.observe(FailureReason::WorkerOffline, None);
    assert_eq!(gate.consecutive_task_failures, 1);
    assert!(!gate.is_tripped());
    gate = gate.observe(FailureReason::OpencodeFailed, None);
    assert_eq!(gate.consecutive_task_failures, 2);
    assert!(gate.is_tripped());

    let reset = gate.reset();
    assert_eq!(reset.consecutive_task_failures, 0);
    assert_eq!(reset.limit, 2);
    assert!(!reset.is_tripped());

    let disabled = RepeatedFailureGate::new(0);
    let observed = disabled.observe(FailureReason::VerifyFailed, None);
    assert_eq!(observed.consecutive_task_failures, 1);
    assert!(!observed.is_tripped());

    let json = serde_json::to_string(&gate).expect("serialize gate");
    let back: RepeatedFailureGate = serde_json::from_str(&json).expect("deserialize gate");
    assert_eq!(back, gate);
}

#[test]
fn configuration_failures_and_review_rejections_do_not_stop_the_streak() {
    let gate = RepeatedFailureGate::new(3)
        .observe(FailureReason::ReviewRejected, None)
        .observe(FailureReason::ReviewRejected, None)
        .observe(FailureReason::ReviewRejected, None);
    assert_eq!(
        gate.consecutive_task_failures, 0,
        "routine review iterations must not trip the repeated-failure gate"
    );
    assert!(!gate.is_tripped());
    let gate = gate
        .observe(FailureReason::ConfigurationFailed, None)
        .observe(FailureReason::BudgetExhausted, None)
        .observe(FailureReason::ReviewerConfigFailed, None)
        .observe(FailureReason::AuditReportInvalid, None);
    assert_eq!(gate.consecutive_task_failures, 0);
    assert!(!gate.is_tripped());

    let rejected = gate
        .observe(FailureReason::ReviewRejected, None)
        .observe(FailureReason::ReviewRejected, None);
    assert_eq!(rejected.consecutive_task_failures, 0);
    assert!(!rejected.is_tripped());
}

#[test]
fn provider_auth_and_config_agent_errors_are_configuration_not_task_failures() {
    for (code, message, provider_auth) in [
        (
            Some("provider.auth"),
            "This ChatGPT sign-in has expired or was revoked. Connect again.",
            true,
        ),
        (
            Some("ProviderAuthError"),
            "Provider sign-in expired; connect again.",
            true,
        ),
        (Some("provider.auth"), "upstream request failed", true),
        (Some("provider.auth"), "", true),
        (
            Some("provider.unauthorized"),
            "Provider rejected credentials.",
            true,
        ),
        (Some("invalid_api_key"), "API key is invalid.", true),
        (
            Some("provider.config"),
            "Provider is not configured.",
            false,
        ),
        (Some("provider.config"), "upstream request failed", false),
        (
            Some("ProviderConfigError"),
            "Missing provider configuration.",
            false,
        ),
        (
            None,
            "This ChatGPT sign-in has expired or was revoked. Connect again.",
            true,
        ),
        (None, "Provider configuration is invalid.", false),
    ] {
        assert_eq!(
            is_provider_auth_error(code, message),
            provider_auth,
            "{code:?} {message:?} provider auth marker"
        );
        assert_eq!(
            agent_error_failure_reason(code, message),
            FailureReason::ConfigurationFailed,
            "{code:?} {message:?}"
        );
        assert!(
            is_configuration_agent_error_code(code.unwrap_or("provider.config")),
            "{code:?}"
        );
        assert_eq!(
            configuration_agent_error_code(code, message),
            Some(if provider_auth {
                "provider.auth"
            } else {
                "provider.config"
            }),
            "{code:?} {message:?} canonical configuration code"
        );
        let configuration =
            RepeatedFailureGate::new(1).observe(FailureReason::ConfigurationFailed, Some(message));
        assert_eq!(configuration.consecutive_task_failures, 0);
        assert!(!configuration.is_tripped());
        assert!(!is_task_attributable_failure(
            FailureReason::ConfigurationFailed,
            None
        ));
    }
}

#[test]
fn provider_auth_freeform_text_and_generic_codes_stay_task_attributable() {
    // Generic error codes, partial/prefixed diagnostic text and code-like substrings never
    // trigger provider auth/config classification.
    for (code, message) in [
        (Some("ProviderError"), "provider rejected request"),
        (
            Some("ProviderError"),
            "authentication failed; connect again",
        ),
        (
            Some("ProviderError"),
            "This ChatGPT sign-in has expired or was revoked. Connect again.",
        ),
        (Some("auth"), "authentication failed"),
        (Some("config"), "configuration error"),
        (
            Some("ProviderError"),
            "verify output mentions provider.auth",
        ),
        (None, "This ChatGPT sign-in has expired"),
        (None, "sign-in has expired"),
        (None, "sign-in was revoked"),
        (
            None,
            "OpenCode agent failed: This ChatGPT sign-in has expired or was revoked. Connect again.",
        ),
        (None, "Provider is not configured in this workspace"),
        (None, "provider.config"),
        (None, "provider configuration is invalid"),
    ] {
        assert!(
            !is_provider_auth_error(code, message),
            "{code:?} {message:?}"
        );
        assert_eq!(
            agent_error_failure_reason(code, message),
            FailureReason::OpencodeFailed,
            "{code:?} {message:?}"
        );
        assert_eq!(
            configuration_agent_error_code(code, message),
            None,
            "{code:?} {message:?}"
        );
    }
    for code in [
        "ProviderError",
        "auth",
        "config",
        "forbidden",
        "unauthorized",
        "opencode_failed",
        "",
    ] {
        assert!(!is_configuration_agent_error_code(code), "{code}");
    }
    assert_eq!(
        agent_error_failure_reason(Some("ProviderError"), "provider rejected request"),
        FailureReason::OpencodeFailed
    );
    // Freeform feedback/verify output is not scanned for provider auth markers.
    assert_eq!(
        classify_failure(
            FailureReason::OpencodeFailed,
            Some("This ChatGPT sign-in has expired or was revoked. Connect again.")
        ),
        FailureClass::TaskAttributable
    );
    assert!(is_task_attributable_failure(
        FailureReason::OpencodeFailed,
        Some("provider rejected request")
    ));
    assert!(is_task_attributable_failure(
        FailureReason::VerifyFailed,
        Some("OpenCode agent failed: This ChatGPT sign-in has expired or was revoked.")
    ));
}
