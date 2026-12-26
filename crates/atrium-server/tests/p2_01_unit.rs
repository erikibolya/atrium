//! P2-01 unit tests: error-envelope mapping, enum/core alignment parsers, config defaults and
//! lease-token debug redaction.

use atrium_contracts::domain as wire_domain;
use atrium_core::{FailureClass, FailureReason, RunStatus, TaskKind, TaskStatus};
use atrium_server::error::{ApiError, ErrorCode};
use atrium_server::queue::{
    ClaimedCommand, CommandCompletionStatus, CommandKind, CommandStatus, CompleteCommandRequest,
    ProjectLoopState, QueueConfig, QueueError, RenewLeaseRequest, ReviewDecisionSource,
    ReviewDecisionVerdict, WorkerCommandRecord, WorkerStatus, parse_failure_class,
    parse_failure_reason, parse_run_status, parse_task_kind, parse_task_status,
};
use axum::http::StatusCode;
use serde_json::json;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

#[test]
fn queue_error_maps_to_contract_envelope_codes_and_statuses() {
    let cases: Vec<(QueueError, ErrorCode, StatusCode)> = vec![
        (
            QueueError::Validation("Invalid queue request."),
            ErrorCode::ValidationFailed,
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            QueueError::NotFound("task"),
            ErrorCode::NotFound,
            StatusCode::NOT_FOUND,
        ),
        (
            QueueError::Forbidden("not allowed"),
            ErrorCode::Forbidden,
            StatusCode::FORBIDDEN,
        ),
        (
            QueueError::WorkerRevoked,
            ErrorCode::Forbidden,
            StatusCode::FORBIDDEN,
        ),
        (
            QueueError::RevisionConflict { current: 7 },
            ErrorCode::RevisionConflict,
            StatusCode::CONFLICT,
        ),
        (
            QueueError::Conflict("Task cannot be queued."),
            ErrorCode::Conflict,
            StatusCode::CONFLICT,
        ),
        (
            QueueError::IdempotencyConflict("Idempotency key reused."),
            ErrorCode::IdempotencyConflict,
            StatusCode::CONFLICT,
        ),
        (
            QueueError::LeaseLost,
            ErrorCode::LeaseLost,
            StatusCode::CONFLICT,
        ),
        (
            QueueError::PayloadTooLarge { max_bytes: 65_536 },
            ErrorCode::PayloadTooLarge,
            StatusCode::PAYLOAD_TOO_LARGE,
        ),
        (
            QueueError::CorruptRow("row"),
            ErrorCode::InternalError,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            QueueError::TokenGeneration,
            ErrorCode::InternalError,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            QueueError::Internal("internal"),
            ErrorCode::InternalError,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
    ];
    for (error, expected_code, expected_status) in cases {
        let display = format!("{error}");
        assert!(
            !display.contains("TEST_"),
            "queue error display leaked test marker: {display}"
        );
        let api: ApiError = error.into();
        assert_eq!(api.code(), expected_code);
        assert_eq!(api.status(), expected_status);
    }
}

#[test]
#[allow(clippy::too_many_lines)]
fn enum_parsers_round_trip_core_and_queue_vocabularies() {
    for status in [
        TaskStatus::Backlog,
        TaskStatus::Ready,
        TaskStatus::Running,
        TaskStatus::Review,
        TaskStatus::Done,
        TaskStatus::Blocked,
        TaskStatus::Cancelled,
    ] {
        assert_eq!(parse_task_status(status.as_str()), Some(status));
        assert_eq!(
            atrium_contracts::domain::TaskStatus::from(status).as_str(),
            status.as_str()
        );
    }
    for kind in [
        TaskKind::Implementation,
        TaskKind::DesignStudy,
        TaskKind::Audit,
        TaskKind::VisualTask,
    ] {
        assert_eq!(parse_task_kind(kind.as_str()), Some(kind));
        assert_eq!(wire_domain::TaskKind::from(kind).as_str(), kind.as_str());
    }
    for status in [
        RunStatus::Starting,
        RunStatus::Running,
        RunStatus::WaitingForApproval,
        RunStatus::Succeeded,
        RunStatus::Failed,
        RunStatus::Cancelled,
    ] {
        assert_eq!(parse_run_status(status.as_str()), Some(status));
        assert_eq!(
            wire_domain::RunStatus::from(status).as_str(),
            status.as_str()
        );
    }
    for class in [
        FailureClass::Infrastructure,
        FailureClass::TaskAttributable,
        FailureClass::ReviewRejection,
        FailureClass::Configuration,
    ] {
        assert_eq!(parse_failure_class(class.as_str()), Some(class));
        assert_eq!(
            wire_domain::FailureClass::from(class).as_str(),
            class.as_str()
        );
    }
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
        FailureReason::VerifyFailed,
        FailureReason::VerifyDirtyTree,
        FailureReason::EmptyDiff,
        FailureReason::OpencodeFailed,
        FailureReason::Unexpected,
        FailureReason::ReviewRejected,
        FailureReason::ConfigurationFailed,
        FailureReason::ReviewerConfigFailed,
        FailureReason::BudgetExhausted,
        FailureReason::AuditReportInvalid,
    ] {
        assert_eq!(parse_failure_reason(reason.as_str()), Some(reason));
        assert_eq!(
            wire_domain::FailureReason::from(reason).as_str(),
            reason.as_str()
        );
    }
    for kind in CommandKind::ALL {
        assert_eq!(CommandKind::parse(kind.as_str()), Some(*kind));
    }
    for status in [
        CommandStatus::Queued,
        CommandStatus::Claimed,
        CommandStatus::Running,
        CommandStatus::Completed,
        CommandStatus::Failed,
        CommandStatus::Cancelled,
    ] {
        assert_eq!(CommandStatus::parse(status.as_str()), Some(status));
    }
    for status in [
        CommandCompletionStatus::Succeeded,
        CommandCompletionStatus::Failed,
        CommandCompletionStatus::Cancelled,
    ] {
        assert_eq!(
            CommandCompletionStatus::parse(status.as_str()),
            Some(status)
        );
    }
    for state in [
        ProjectLoopState::Active,
        ProjectLoopState::Paused,
        ProjectLoopState::Draining,
    ] {
        assert_eq!(ProjectLoopState::parse(state.as_str()), Some(state));
    }
    for source in [
        ReviewDecisionSource::ReviewerAgent,
        ReviewDecisionSource::Human,
        ReviewDecisionSource::System,
    ] {
        assert_eq!(ReviewDecisionSource::parse(source.as_str()), Some(source));
    }
    for verdict in [
        ReviewDecisionVerdict::Approve,
        ReviewDecisionVerdict::Reject,
        ReviewDecisionVerdict::RequestChanges,
    ] {
        assert_eq!(
            ReviewDecisionVerdict::parse(verdict.as_str()),
            Some(verdict)
        );
    }
    for status in [
        WorkerStatus::Idle,
        WorkerStatus::Busy,
        WorkerStatus::Draining,
        WorkerStatus::Updating,
        WorkerStatus::Degraded,
        WorkerStatus::Offline,
    ] {
        assert_eq!(WorkerStatus::parse(status.as_str()), Some(status));
    }
}

#[test]
fn queue_config_defaults_are_documented_and_stable() {
    let config = QueueConfig::default();
    assert_eq!(config.lease_ttl, Duration::seconds(120));
    assert_eq!(config.max_lease_extend, Duration::seconds(3_600));
    assert_eq!(config.worker_offline_after, Duration::seconds(300));
    assert!(config.recover_expired_before_claim);
    assert_eq!(QueueConfig::default().lease_ttl.whole_seconds(), 120);
}

#[test]
fn sensitive_lease_tokens_are_redacted_from_debug_output() {
    let now = OffsetDateTime::from_unix_timestamp(1_800_000_000).expect("timestamp");
    let command = WorkerCommandRecord {
        id: Uuid::now_v7(),
        project_id: Uuid::now_v7(),
        task_id: Some(Uuid::now_v7()),
        run_id: None,
        kind: CommandKind::RunTask,
        status: CommandStatus::Running,
        idempotency_key: "run_task:test:1".to_owned(),
        payload: json!({}),
        result: None,
        priority: 0,
        worker_id: Some(Uuid::now_v7()),
        lease_id: Some(Uuid::now_v7()),
        lease_expires_at: Some(now),
        attempt: 1,
        claimed_at: Some(now),
        started_at: Some(now),
        finished_at: None,
        created_at: now,
        updated_at: now,
    };
    let claimed = ClaimedCommand {
        command,
        lease_id: Uuid::now_v7(),
        lease_token: "TEST_LeaseTokenSecretValue".to_owned(),
        lease_expires_at: now,
        attempt: 1,
        run: None,
        design_references: Some("TEST_PrivateDesignReference".to_owned()),
    };
    let debug = format!("{claimed:?}");
    assert!(!debug.contains("TEST_LeaseTokenSecretValue"));
    assert!(!debug.contains("TEST_PrivateDesignReference"));
    assert!(debug.contains("<redacted>"));
    let renew = RenewLeaseRequest {
        command_id: Uuid::now_v7(),
        worker_id: Uuid::now_v7(),
        lease_id: Uuid::now_v7(),
        lease_token: "TEST_RenewTokenSecretValue".to_owned(),
        extend_ms: None,
        now,
    };
    let debug = format!("{renew:?}");
    assert!(!debug.contains("TEST_RenewTokenSecretValue"));
    assert!(debug.contains("<redacted>"));
    let complete = CompleteCommandRequest {
        command_id: Uuid::now_v7(),
        worker_id: Uuid::now_v7(),
        lease_id: Uuid::now_v7(),
        lease_token: "TEST_CompleteTokenSecret".to_owned(),
        idempotency_key: None,
        status: CommandCompletionStatus::Succeeded,
        result: Some(json!({"ok": true})),
        error: None,
        usage: None,
        artifacts: Vec::new(),
        started_at: None,
        finished_at: None,
        now,
    };
    let debug = format!("{complete:?}");
    assert!(!debug.contains("TEST_CompleteTokenSecret"));
    assert!(debug.contains("<redacted>"));
}
