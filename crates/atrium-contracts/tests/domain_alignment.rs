//! Contract-to-core serialization and conversion alignment tests.

use atrium_contracts::domain::{
    FailureClass, FailureReason, MergePolicy, ProtocolFailureClass, ReviewEvidence,
    ReviewFeedbackAction, ReviewFeedbackReason, ReviewFinding, ReviewFindingSeverity,
    ReviewVerdict, RunStatus, TaskKind, TaskStatus,
};
use atrium_core as core;

fn assert_wire_matches_core<W, C>(core_values: &[C], wire_values: &[W])
where
    W: serde::Serialize + Copy + PartialEq + std::fmt::Debug + AsWireStr,
    C: serde::Serialize + Copy + PartialEq + std::fmt::Debug,
    W: From<C> + Into<C>,
{
    assert_eq!(core_values.len(), wire_values.len());
    for (core_value, wire_value) in core_values.iter().zip(wire_values) {
        let core_json = serde_json::to_value(core_value).unwrap();
        let wire_json = serde_json::to_value(wire_value).unwrap();
        assert_eq!(core_json, wire_json);
        assert_eq!(
            wire_json,
            serde_json::Value::String(wire_value.wire_name().to_owned())
        );
        let converted: W = (*core_value).into();
        assert_eq!(converted, *wire_value);
        let roundtrip: C = (*wire_value).into();
        assert_eq!(roundtrip, *core_value);
    }
}

trait AsWireStr {
    fn wire_name(&self) -> &str;
}

macro_rules! impl_as_wire_str {
    ($($ty:ty),* $(,)?) => {
        $(impl AsWireStr for $ty {
            fn wire_name(&self) -> &str {
                self.as_str()
            }
        })*
    };
}

impl_as_wire_str!(
    TaskStatus,
    TaskKind,
    RunStatus,
    MergePolicy,
    FailureClass,
    FailureReason,
    ReviewVerdict,
    ReviewFindingSeverity,
    ReviewFeedbackAction,
    ReviewFeedbackReason,
);

#[test]
fn task_and_run_enums_match_core_serialization() {
    assert_wire_matches_core(
        &[
            core::TaskStatus::Backlog,
            core::TaskStatus::Ready,
            core::TaskStatus::Running,
            core::TaskStatus::Review,
            core::TaskStatus::Done,
            core::TaskStatus::Blocked,
            core::TaskStatus::Cancelled,
        ],
        TaskStatus::ALL,
    );
    assert_wire_matches_core(
        &[
            core::TaskKind::Implementation,
            core::TaskKind::DesignStudy,
            core::TaskKind::Audit,
            core::TaskKind::VisualTask,
        ],
        TaskKind::ALL,
    );
    assert_wire_matches_core(
        &[
            core::RunStatus::Starting,
            core::RunStatus::Running,
            core::RunStatus::WaitingForApproval,
            core::RunStatus::Succeeded,
            core::RunStatus::Failed,
            core::RunStatus::Cancelled,
        ],
        RunStatus::ALL,
    );
    assert_wire_matches_core(
        &[
            core::MergePolicy::HumanApproval,
            core::MergePolicy::FullAutonomy,
        ],
        MergePolicy::ALL,
    );
}

#[test]
fn failure_and_review_enums_match_core_serialization() {
    assert_wire_matches_core(
        &[
            core::FailureClass::Infrastructure,
            core::FailureClass::TaskAttributable,
            core::FailureClass::ReviewRejection,
            core::FailureClass::Configuration,
        ],
        FailureClass::ALL,
    );
    assert_wire_matches_core(
        &[
            core::FailureReason::WorkerOffline,
            core::FailureReason::OpencodeOffline,
            core::FailureReason::WorktreeFailed,
            core::FailureReason::Timeout,
            core::FailureReason::LeaseExpired,
            core::FailureReason::LeaseLost,
            core::FailureReason::SandboxUnavailable,
            core::FailureReason::RendererEnvironmentFailed,
            core::FailureReason::ArtifactIoFailed,
            core::FailureReason::Infrastructure,
            core::FailureReason::VerifyFailed,
            core::FailureReason::VerificationUnavailable,
            core::FailureReason::VerifyDirtyTree,
            core::FailureReason::EmptyDiff,
            core::FailureReason::OpencodeFailed,
            core::FailureReason::Unexpected,
            core::FailureReason::ReviewRejected,
            core::FailureReason::ConfigurationFailed,
            core::FailureReason::ReviewerConfigFailed,
            core::FailureReason::BudgetExhausted,
            core::FailureReason::AuditReportInvalid,
        ],
        FailureReason::ALL,
    );
    assert_wire_matches_core(
        &[
            core::ReviewVerdict::Approve,
            core::ReviewVerdict::Reject,
            core::ReviewVerdict::Error,
        ],
        ReviewVerdict::ALL,
    );
    assert_wire_matches_core(
        &[
            core::ReviewFindingSeverity::Blocker,
            core::ReviewFindingSeverity::Major,
            core::ReviewFindingSeverity::Minor,
            core::ReviewFindingSeverity::Nit,
        ],
        ReviewFindingSeverity::ALL,
    );
    assert_wire_matches_core(
        &[
            core::ReviewFeedbackAction::Retry,
            core::ReviewFeedbackAction::Split,
            core::ReviewFeedbackAction::Block,
        ],
        ReviewFeedbackAction::ALL,
    );
    assert_wire_matches_core(
        &[
            core::ReviewFeedbackReason::NewFeedback,
            core::ReviewFeedbackReason::SameSignature,
            core::ReviewFeedbackReason::DistinctSignatureLimit,
            core::ReviewFeedbackReason::MultipleBlockers,
            core::ReviewFeedbackReason::AgentBudget,
            core::ReviewFeedbackReason::BudgetExhausted,
            core::ReviewFeedbackReason::ConfigurationFailure,
            core::ReviewFeedbackReason::ExternalDependency,
            core::ReviewFeedbackReason::ScopeBudgetEscalation,
        ],
        ReviewFeedbackReason::ALL,
    );
}

#[test]
fn protocol_failure_class_maps_to_core_failure_class() {
    assert_eq!(
        core::FailureClass::from(ProtocolFailureClass::Infrastructure),
        core::FailureClass::Infrastructure
    );
    assert_eq!(
        core::FailureClass::from(ProtocolFailureClass::Task),
        core::FailureClass::TaskAttributable
    );
    assert_eq!(
        ProtocolFailureClass::try_from(core::FailureClass::Infrastructure),
        Ok(ProtocolFailureClass::Infrastructure)
    );
    assert_eq!(
        ProtocolFailureClass::try_from(core::FailureClass::TaskAttributable),
        Ok(ProtocolFailureClass::Task)
    );
    assert_eq!(
        ProtocolFailureClass::try_from(core::FailureClass::ReviewRejection),
        Err(())
    );
    assert_eq!(
        serde_json::to_value(ProtocolFailureClass::Task).unwrap(),
        "task"
    );
    assert_eq!(
        serde_json::to_value(ProtocolFailureClass::Infrastructure).unwrap(),
        "infrastructure"
    );
}

#[test]
fn review_evidence_finding_and_signature_alignment() {
    let core_finding = core::ReviewFinding::new(
        "src/lib.rs",
        Some(12),
        core::ReviewFindingSeverity::Blocker,
        "Tests fail",
    );
    let wire_finding: ReviewFinding = core_finding.clone().into();
    assert_eq!(wire_finding.file, "src/lib.rs");
    assert_eq!(wire_finding.line, Some(12));
    assert_eq!(wire_finding.severity, ReviewFindingSeverity::Blocker);
    let back: core::ReviewFinding = wire_finding.into();
    assert_eq!(back, core_finding);

    let core_evidence = core::ReviewEvidence {
        verdict: Some(core::ReviewVerdict::Reject),
        error_code: Some("review_failed".to_owned()),
        summary: Some("Needs work".to_owned()),
        findings: vec![core_finding],
        error: None,
        feedback: Some("Fix tests".to_owned()),
    };
    let signature = core::ReviewFeedbackSignature::compute(&core_evidence).unwrap();
    let wire_evidence: ReviewEvidence = core_evidence.clone().into();
    let back_evidence: core::ReviewEvidence = wire_evidence.into();
    assert_eq!(
        core::ReviewFeedbackSignature::compute(&back_evidence).unwrap(),
        signature
    );
}

#[test]
fn wire_id_conversions_are_explicit() {
    let core_project =
        core::ProjectId::new("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00".parse().unwrap());
    let wire_project: atrium_contracts::ProjectId = core_project.into();
    assert_eq!(wire_project.to_string(), core_project.to_string());
    let core_back: core::ProjectId = wire_project.into();
    assert_eq!(core_back, core_project);
}
