//! Realtime event envelope, payload, SSE and WebSocket contract tests.

#![allow(clippy::too_many_lines)]

mod common;

use atrium_contracts::common::ActorRef;
use atrium_contracts::design::{DesignDecisionKind, DesignStudyStatus};
use atrium_contracts::errors::{ApiErrorBody, ApiErrorEnvelope, ErrorCode};
use atrium_contracts::events::*;
use atrium_contracts::ops::{AuditOutcome, ProjectLoopState};
use atrium_contracts::reviews::{ReviewDecisionSource, ReviewDecisionVerdict};
use atrium_contracts::scopes::Scope;
use atrium_contracts::*;
use common::*;
use serde_json::{Value, json};

fn roundtrip<T>(value: &T)
where
    T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let json = serde_json::to_value(value).unwrap();
    let parsed: T = serde_json::from_value(json).unwrap();
    assert_eq!(&parsed, value);
}

#[test]
fn event_task_updated_golden_fixture() {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/event_task_updated.json")).unwrap();
    let envelope: EventEnvelope<TaskUpdatedPayload> =
        serde_json::from_value(fixture.clone()).unwrap();
    assert_eq!(envelope.id.to_string(), EVENT_ID);
    assert_eq!(envelope.seq, 1042);
    assert_eq!(envelope.event_type.as_str(), "task.updated");
    assert_eq!(envelope.version, 1);
    assert_eq!(envelope.actor, ActorRef::user(ACCOUNT_ID));
    assert_eq!(envelope.resource.as_ref().unwrap().kind, "task");
    assert_eq!(envelope.resource.as_ref().unwrap().revision, Some(7));
    assert_eq!(envelope.payload.status, Some(TaskStatus::Running));
    assert_eq!(envelope.payload.priority, Some(10));
    assert_eq!(
        envelope.payload.changed_fields,
        vec!["priority".to_owned(), "status".to_owned()]
    );
    assert!(envelope.validate_envelope().is_ok());
    assert_eq!(serde_json::to_value(&envelope).unwrap(), fixture);

    let raw: RawEventEnvelope = serde_json::from_value(fixture.clone()).unwrap();
    assert_eq!(raw.event_type.known(), Some(KnownEventType::TaskUpdated));
    assert_eq!(raw.payload["changed_fields"], json!(["priority", "status"]));
}

#[test]
fn event_envelope_tolerates_unknown_fields_and_unknown_types() {
    let json = json!({
        "id": EVENT_ID,
        "seq": 9,
        "stream_id": format!("account:{ACCOUNT_ID}"),
        "type": "future.something_happened",
        "version": 2,
        "project_id": null,
        "occurred_at": CREATED_AT,
        "actor": {"kind": "system", "id": "system", "extra": "ignored"},
        "payload": {"anything": [1, 2, 3], "nested": {"ok": true}},
        "future_top_level": true
    });
    let envelope: RawEventEnvelope = serde_json::from_value(json).unwrap();
    assert_eq!(envelope.stream_id, StreamId::account(id(ACCOUNT_ID)));
    assert_eq!(envelope.project_id, None);
    assert_eq!(envelope.event_type.as_str(), "future.something_happened");
    assert_eq!(envelope.event_type.known(), None);
    assert_eq!(envelope.version, 2);
    assert_eq!(envelope.payload["anything"], json!([1, 2, 3]));
    assert!(envelope.validate_envelope().is_ok());
    let serialized = serde_json::to_value(&envelope).unwrap();
    assert_eq!(serialized["project_id"], Value::Null);
    assert_eq!(serialized["type"], "future.something_happened");
    assert_eq!(serialized["payload"]["anything"], json!([1, 2, 3]));
}

#[test]
fn event_envelope_validation_flags_stream_project_mismatch() {
    let wrong_project = id::<ProjectId>(ACCOUNT2_ID);
    let valid = EventEnvelope::new(
        id(EVENT_ID),
        1,
        StreamId::project(id(PROJECT_ID)),
        KnownEventType::TaskCreated,
        Some(id(PROJECT_ID)),
        ts(CREATED_AT),
        ActorRef::user(ACCOUNT_ID),
        serde_json::json!({}),
    );
    assert!(valid.validate_envelope().is_ok());

    let wrong_project = EventEnvelope {
        project_id: Some(wrong_project),
        ..valid.clone()
    };
    let issues = wrong_project.validate_envelope().unwrap_err();
    assert!(issues.iter().any(|issue| issue.path == "/project_id"));

    let missing_project = RawEventEnvelope {
        project_id: None,
        ..valid.clone()
    };
    assert!(
        missing_project
            .validate_envelope()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/project_id")
    );

    let invalid = RawEventEnvelope {
        seq: 0,
        version: 0,
        actor: ActorRef::new(ActorKind::System, ""),
        ..valid
    };
    let issues = invalid.validate_envelope().unwrap_err();
    let paths: Vec<&str> = issues.iter().map(|issue| issue.path.as_str()).collect();
    assert_eq!(paths, vec!["/actor/id", "/seq", "/version"]);
}

#[test]
fn event_type_and_stream_id_parsing() {
    for known in KnownEventType::ALL {
        let wire = serde_json::to_value(known).unwrap();
        assert_eq!(wire, Value::String(known.as_str().to_owned()));
        assert_eq!(KnownEventType::from_wire(known.as_str()), Some(*known));
        let event_type: EventType = (*known).into();
        assert_eq!(event_type.as_str(), known.as_str());
        assert_eq!(event_type.known(), Some(*known));
        let parsed: EventType = known.as_str().parse().unwrap();
        assert_eq!(parsed, event_type);
        assert_eq!(known.version(), EVENT_SCHEMA_VERSION);
    }
    assert!(EventType::parse("task.updated").is_ok());
    assert!(EventType::parse("").is_err());
    assert!(EventType::parse("Bad Type").is_err());
    assert!(EventType::parse("task.updated:extra").is_err());

    let project_stream = StreamId::project(id(PROJECT_ID));
    assert_eq!(project_stream.to_string(), format!("project:{PROJECT_ID}"));
    assert_eq!(project_stream.stream_type(), StreamType::Project);
    assert_eq!(
        StreamId::parse(&format!("project:{PROJECT_ID}")).unwrap(),
        project_stream
    );
    let account_stream = StreamId::account(id(ACCOUNT_ID));
    assert_eq!(
        StreamId::parse(&format!("account:{ACCOUNT_ID}")).unwrap(),
        account_stream
    );
    let run_stream = StreamId::run(id(RUN_ID));
    assert_eq!(
        StreamId::parse(&format!("run:{RUN_ID}")).unwrap(),
        run_stream
    );
    for bad in [
        "project:not-a-uuid",
        "worker:0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00",
        "project:0193b7a2-5c1e-4f30-9a44-2b8f1c6d9e00",
        "project",
    ] {
        assert!(StreamId::parse(bad).is_err(), "{bad}");
    }
    assert_eq!(
        serde_json::to_value(project_stream).unwrap(),
        format!("project:{PROJECT_ID}")
    );
}

#[test]
fn project_lifecycle_and_capture_holds_have_registered_payloads() {
    for (wire, schema) in [
        ("project.restored", "ProjectEventPayload"),
        ("project.deleted", "ProjectEventPayload"),
        ("project.permanently_deleted", "ProjectEventPayload"),
        ("task.deleted", "TaskDeletedPayload"),
        ("task.permanently_deleted", "TaskDeletedPayload"),
        ("capture.evidence_missing", "CaptureEvidencePayload"),
        ("capture.evidence_restored", "CaptureEvidencePayload"),
    ] {
        assert!(
            EVENT_CATALOG
                .iter()
                .any(|entry| entry.event_type.as_str() == wire && entry.payload_schema == schema),
            "{wire}"
        );
    }
}

#[test]
fn event_catalog_covers_every_known_event_type() {
    assert_eq!(EVENT_CATALOG.len(), KnownEventType::ALL.len());
    for known in KnownEventType::ALL {
        let entry = EVENT_CATALOG
            .iter()
            .find(|entry| entry.event_type == *known)
            .unwrap_or_else(|| panic!("missing catalog entry for {}", known.as_str()));
        assert_eq!(entry.version, 1);
        assert_ne!(entry.payload_schema, "");
        assert_eq!(entry.event_type.version(), entry.version);
    }
}

#[test]
fn design_handoff_changes_share_the_typed_project_event() {
    for event in [
        "design.handoff_created",
        "design.handoff_pending_rebuild",
        "design.handoff_restored",
    ] {
        let entry = EVENT_CATALOG
            .iter()
            .find(|row| row.event_type.as_str() == event)
            .unwrap_or_else(|| panic!("missing catalog entry for {event}"));
        assert_eq!(entry.version, 1);
        assert_eq!(entry.payload_schema, "DesignHandoffEventPayload");
    }
}

#[test]
fn stream_reset_and_payload_families_roundtrip() {
    roundtrip(&StreamResetPayload {
        reason: StreamResetReason::CursorExpired,
        snapshot_required: true,
    });
    assert_eq!(
        serde_json::to_value(StreamResetReason::StreamReset).unwrap(),
        "stream_reset"
    );

    roundtrip(&ProjectEventPayload {
        name: Some("Renamed".to_owned()),
        slug: None,
        status: Some(ProjectStatus::Archived),
        archived_at: Some(ts(UPDATED_AT)),
        changed_fields: vec!["status".to_owned()],
    });
    roundtrip(&MembershipEventPayload {
        account_id: id(ACCOUNT2_ID),
        role: ProjectRole::Member,
        changed_fields: vec!["role".to_owned()],
    });
    let token_payload = TokenEventPayload {
        token_kind: TokenKind::Pat,
        token_id: PAT_ID.to_owned(),
        name: "CLI".to_owned(),
        token_prefix: "atr_pat_TEST".to_owned(),
        scopes: vec![Scope::parse("project:read").unwrap()],
        read_only: Some(true),
    };
    roundtrip(&token_payload);
    let token_json = serde_json::to_string(&token_payload).unwrap();
    assert!(!token_json.contains(FAKE_PAT_TOKEN));
    assert!(!token_json.contains("token_hash"));

    roundtrip(&TaskCreatedPayload {
        title: "New task".to_owned(),
        kind: TaskKind::Implementation,
        status: TaskStatus::Backlog,
        priority: 0,
        parent_id: None,
    });
    roundtrip(&TaskUpdatedPayload {
        title: Some("Renamed".to_owned()),
        status: Some(TaskStatus::Ready),
        priority: Some(5),
        kind: None,
        parent_id: None,
        role_key: Some("programmer".to_owned()),
        changed_fields: vec!["title".to_owned()],
    });
    roundtrip(&TaskStatusChangedPayload {
        from_status: TaskStatus::Ready,
        to_status: TaskStatus::Running,
        reason: None,
    });
    roundtrip(&RunCreatedPayload {
        task_id: id(TASK_ID),
        attempt_number: 1,
        status: RunStatus::Starting,
        agent_id: None,
        temporary_agent_id: None,
    });
    roundtrip(&RunStatusChangedPayload {
        task_id: Some(id(TASK_ID)),
        from_status: RunStatus::Running,
        to_status: RunStatus::Failed,
        failure_class: Some(FailureClass::Infrastructure),
        failure_reason: Some(FailureReason::Timeout),
    });
    roundtrip(&RunEventPayload {
        run_id: id(RUN_ID),
        task_id: Some(id(TASK_ID)),
        event_type: EventType::parse("run.log").unwrap(),
        summary: Some("bounded summary".to_owned()),
        agent_id: None,
        temporary_agent_id: None,
    });
    roundtrip(&ReviewDecisionPayload {
        decision_id: id(REVIEW_DECISION_ID),
        run_id: id(RUN_ID),
        task_id: id(TASK_ID),
        source: ReviewDecisionSource::Human,
        verdict: ReviewDecisionVerdict::Approve,
        feedback_signature: None,
    });
    roundtrip(&WorkerEventPayload {
        worker_id: id(WORKER_ID),
        name: "wsl-worker-1".to_owned(),
        version: "0.1.0".to_owned(),
        build_commit: "9f2c1ab".to_owned(),
        status: "online".to_owned(),
        stale_build: Some(false),
    });
    roundtrip(&ArtifactCreatedPayload {
        artifact_id: id(ARTIFACT_ID),
        kind: Some("screenshot".to_owned()),
        mime: "image/png".to_owned(),
        size_bytes: 123,
        sha256: hash(HASH),
        task_id: Some(id(TASK_ID)),
        run_id: Some(id(RUN_ID)),
    });
    roundtrip(&LoopUpdatedPayload {
        state: ProjectLoopState::Paused,
        pause_reason: Some("provider_auth_required".to_owned()),
        pause_detail: Some("Reconnect the expired provider sign-in.".to_owned()),
        updated_by: Some(id(ACCOUNT_ID)),
        stop_reason: None,
        stop_detail: None,
        stopped_at: None,
        deadline_at: None,
    });
    roundtrip(&LoopUpdatedPayload {
        pause_detail: None,
        pause_reason: None,
        state: ProjectLoopState::Stopped,
        updated_by: None,
        stop_reason: Some(atrium_contracts::ops::ProjectLoopStopReason::Deadline),
        stop_detail: Some("deadline reached".to_owned()),
        stopped_at: Some(ts(CREATED_AT)),
        deadline_at: Some(ts(CREATED_AT)),
    });
    roundtrip(&CaptureEventPayload {
        capture_id: id(CAPTURE_ID),
        kind: CaptureKind::Screenshot,
        source: CaptureSource::Extension,
        round_id: Some(id(ROUND_ID)),
        task_id: None,
        run_id: None,
    });
    roundtrip(&RoundCreatedPayload {
        round_id: id(ROUND_ID),
        capture_id: id(CAPTURE_ID),
        kind: RoundKind::Intake,
        round_number: 1,
        task_id: None,
        run_id: None,
    });
    roundtrip(&DesignStudyEventPayload {
        study_id: id(DESIGN_STUDY_ID),
        task_id: Some(id(TASK_ID)),
        status: DesignStudyStatus::AwaitingDecision,
    });
    roundtrip(&DesignVariantReadyPayload {
        study_id: id(DESIGN_STUDY_ID),
        variant_id: id(DESIGN_VARIANT_ID),
        name: "Desktop".to_owned(),
    });
    roundtrip(&DesignDecisionEventPayload {
        decision_id: id(DESIGN_DECISION_ID),
        study_id: id(DESIGN_STUDY_ID),
        variant_id: Some(id(DESIGN_VARIANT_ID)),
        decision: DesignDecisionKind::ApproveVariant,
        implementation_task_id: Some(id(TASK_ID)),
    });
    roundtrip(&KnowledgeProposedPayload {
        document_id: id(KNOWLEDGE_DOC_ID),
        scope: KnowledgeScope::Project,
        key: Some("project-guidelines".to_owned()),
        title: "Guidelines".to_owned(),
    });
    roundtrip(&KnowledgeActivatedPayload {
        document_id: id(KNOWLEDGE_DOC_ID),
        scope: KnowledgeScope::Role,
        key: Some("programmer".to_owned()),
        version: 2,
    });
    roundtrip(&KnowledgeSupersededPayload {
        document_id: id(KNOWLEDGE_DOC_ID),
        superseded_by: None,
    });
    roundtrip(&BudgetUpdatedPayload {
        scope: BudgetScope::Project,
        limit_micros: Some(10_000_000),
        spent_micros: Some(250_000),
    });
    roundtrip(&BudgetExhaustedPayload {
        scope: BudgetScope::Daily,
        limit_micros: 10_000_000,
        spent_micros: 10_000_001,
    });
    roundtrip(&BudgetBoostExpiredPayload {
        boost_id: "boost-1".to_owned(),
        released_slots: 2,
    });
    roundtrip(&AuditCreatedPayload {
        audit_event_id: id(AUDIT_ID),
        action: "project.created".to_owned(),
        outcome: AuditOutcome::Success,
    });
}

#[test]
fn sse_framing_roundtrip_and_constants() {
    let envelope = EventEnvelope::new(
        id(EVENT_ID),
        1042,
        StreamId::project(id(PROJECT_ID)),
        KnownEventType::TaskUpdated,
        Some(id(PROJECT_ID)),
        ts(CREATED_AT),
        ActorRef::user(ACCOUNT_ID),
        TaskUpdatedPayload {
            title: None,
            status: Some(TaskStatus::Running),
            priority: Some(10),
            kind: None,
            parent_id: None,
            role_key: None,
            changed_fields: vec![],
        },
    );
    let frame = format_sse_event(&envelope).unwrap();
    assert!(frame.starts_with("id: 1042\nevent: task.updated\ndata: {"));
    assert!(frame.ends_with("}\n\n"));
    assert!(!frame.contains('\r'));

    let parsed = parse_sse_frames(&frame);
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].id, "1042");
    assert_eq!(parsed[0].event, "task.updated");
    let decoded: EventEnvelope<TaskUpdatedPayload> = serde_json::from_str(&parsed[0].data).unwrap();
    assert_eq!(decoded, envelope);

    assert_eq!(format_sse_retry(), "retry: 3000\n\n");
    assert_eq!(format_sse_keepalive(), ": keepalive\n\n");
    assert_eq!(SSE_RETRY_MS, 3000);
    assert_eq!(SSE_KEEPALIVE_SECS, 15);
    assert_eq!(MIN_RETAINED_EVENTS, 1000);
    assert_eq!(MIN_RETAINED_SECS, 300);

    let combined = format!("retry: 3000\n\n: keepalive\n\n{frame}{frame}");
    let frames = parse_sse_frames(&combined);
    assert_eq!(frames.len(), 2);
    assert_eq!(frames[0], frames[1]);
}

#[test]
fn websocket_frames_roundtrip_and_client_frames_are_strict() {
    let subscribe = WsClientFrame::Subscribe {
        stream_id: StreamId::project(id(PROJECT_ID)),
        last_seq: 1042,
    };
    let value = serde_json::to_value(&subscribe).unwrap();
    assert_eq!(
        value,
        json!({
            "type": "subscribe",
            "stream_id": format!("project:{PROJECT_ID}"),
            "last_seq": 1042
        })
    );
    roundtrip(&subscribe);
    let default_last_seq: WsClientFrame = serde_json::from_value(json!({
        "type": "subscribe",
        "stream_id": format!("project:{PROJECT_ID}")
    }))
    .unwrap();
    assert_eq!(
        default_last_seq,
        WsClientFrame::Subscribe {
            stream_id: StreamId::project(id(PROJECT_ID)),
            last_seq: 0
        }
    );
    roundtrip(&WsClientFrame::Unsubscribe {
        stream_id: StreamId::run(id(RUN_ID)),
    });
    let ping = WsClientFrame::Ping;
    assert_eq!(
        serde_json::to_value(&ping).unwrap(),
        json!({"type": "ping"})
    );
    roundtrip(&ping);
    assert!(
        serde_json::from_value::<WsClientFrame>(json!({
            "type": "ping",
            "extra": 1
        }))
        .is_err()
    );
    assert!(serde_json::from_value::<WsClientFrame>(json!({"type": "unknown"})).is_err());

    roundtrip(&WsServerFrame::Pong);
    let envelope = EventEnvelope::new(
        id(EVENT_ID),
        1,
        StreamId::project(id(PROJECT_ID)),
        KnownEventType::StreamReset,
        Some(id(PROJECT_ID)),
        ts(CREATED_AT),
        ActorRef::system("server"),
        StreamResetPayload {
            reason: StreamResetReason::CursorExpired,
            snapshot_required: true,
        },
    );
    let raw_envelope: RawEventEnvelope =
        serde_json::from_value(serde_json::to_value(&envelope).unwrap()).unwrap();
    let event_frame = WsServerFrame::Event {
        event: raw_envelope,
    };
    let value = serde_json::to_value(&event_frame).unwrap();
    assert_eq!(value["type"], "event");
    assert_eq!(value["event"]["type"], "stream.reset");
    roundtrip(&event_frame);

    let error_body =
        ApiErrorEnvelope::new(ErrorCode::LeaseLost, "Lease was lost.", id(REQUEST_ID)).error;
    let error_frame = WsServerFrame::Error {
        error: error_body.clone(),
    };
    let value = serde_json::to_value(&error_frame).unwrap();
    assert_eq!(value["type"], "error");
    let parsed: WsServerFrame = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(parsed, error_frame);
    let parsed_body: ApiErrorBody = serde_json::from_value(value["error"].clone()).unwrap();
    assert_eq!(parsed_body, error_body);
}
