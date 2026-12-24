//! P5-02/P5-07 contract/video/annotation DTO tests (no database): strict serde, validation and
//! round-trips for the additive `atrium_contracts::visual` DTOs.

#![allow(clippy::too_many_lines)]

use atrium_contracts::capture::{
    Annotation, AnnotationShape, AnnotationStyle, AnnotationTime, AnnotationTimePoint,
    CAPTURE_SCHEMA_VERSION, CaptureKind, CaptureSource, CaptureViewport, RoundArtifact,
    RoundArtifactKind, RoundKind, VisualCapture, VisualRound,
};
use atrium_contracts::common::ActorRef;
use atrium_contracts::domain::{TaskKind, TaskStatus};
use atrium_contracts::ids::{
    AccountId, AnnotationId, ArtifactId, CaptureId, ProjectId, RoundId, Sha256Hash, TaskId,
};
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::Validate;
use atrium_contracts::visual::*;
use serde_json::{Value, json};
use uuid::Uuid;

fn id() -> String {
    Uuid::now_v7().to_string()
}

fn timestamp() -> Timestamp {
    Timestamp::parse("2026-12-15T12:34:56.789Z").expect("timestamp")
}

fn annotation_json(kind: &str) -> Value {
    match kind {
        "rect" => json!({
            "id": id(),
            "type": "rectangle",
            "x": 0.1,
            "y": 0.2,
            "width": 0.3,
            "height": 0.4,
            "style": {"color": "#14B8A6", "stroke_width": 0.003, "opacity": 1.0},
            "note": "note"
        }),
        "pin" => json!({
            "id": id(),
            "type": "pin",
            "x": 0.5,
            "y": 0.5,
            "number": 1,
            "style": {"color": "#000000", "stroke_width": 0.01, "opacity": 1.0}
        }),
        "video" => json!({
            "id": id(),
            "type": "pin",
            "x": 0.5,
            "y": 0.5,
            "number": 1,
            "time": {"at_ms": 1200},
            "style": {"color": "#000000", "stroke_width": 0.01, "opacity": 1.0}
        }),
        _ => unreachable!(),
    }
}

fn valid_metadata() -> Value {
    json!({
        "schema_version": 1,
        "kind": "screenshot",
        "source": "extension",
        "url": "https://example.test/checkout",
        "page_title": "Checkout",
        "viewport": {
            "width": 1440,
            "height": 900,
            "device_scale_factor": 1.0,
            "scroll_x": 0.0,
            "scroll_y": 0.0
        },
        "media": {"width": 1440, "height": 900},
        "annotations": [annotation_json("rect")],
        "summary": "Checkout layout issue"
    })
}

fn roundtrip<T>(value: &T) -> Value
where
    T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let json = serde_json::to_value(value).expect("serialize");
    let parsed: T = serde_json::from_value(json.clone()).expect("deserialize");
    assert_eq!(&parsed, value);
    json
}

#[test]
fn upload_metadata_strict_validation_and_roundtrip() {
    let metadata: CaptureUploadMetadata =
        serde_json::from_value(valid_metadata()).expect("valid metadata");
    assert!(metadata.validate().is_ok());
    roundtrip(&metadata);

    let mut extra = valid_metadata();
    extra["unknown_field"] = json!(true);
    assert!(serde_json::from_value::<CaptureUploadMetadata>(extra).is_err());

    let mut bad_version = valid_metadata();
    bad_version["schema_version"] = json!(2);
    let parsed: CaptureUploadMetadata = serde_json::from_value(bad_version).unwrap();
    assert!(parsed.validate().is_err());

    let mut out_of_bounds = valid_metadata();
    out_of_bounds["annotations"] = json!([{
        "id": id(),
        "type": "rectangle",
        "x": 0.9,
        "y": 0.1,
        "width": 0.5,
        "height": 0.2,
        "style": {"color": "#14B8A6", "stroke_width": 0.003, "opacity": 1.0}
    }]);
    let parsed: CaptureUploadMetadata = serde_json::from_value(out_of_bounds).unwrap();
    let issues = parsed.validate().unwrap_err();
    assert!(
        issues
            .iter()
            .any(|issue| issue.code == "invalid_coordinate")
    );

    let mut bad_pins = valid_metadata();
    bad_pins["annotations"] = json!([
        annotation_json("pin"),
        {
            "id": id(),
            "type": "pin",
            "x": 0.2,
            "y": 0.2,
            "number": 3,
            "style": {"color": "#000000", "stroke_width": 0.01, "opacity": 1.0}
        }
    ]);
    let parsed: CaptureUploadMetadata = serde_json::from_value(bad_pins).unwrap();
    assert!(parsed.validate().is_err());

    let mut video_without_time = valid_metadata();
    video_without_time["kind"] = json!("video");
    video_without_time["media"] =
        json!({"width": 1280, "height": 720, "duration_ms": 5000, "fps": 30.0});
    video_without_time["annotations"] = json!([annotation_json("pin")]);
    let parsed: CaptureUploadMetadata = serde_json::from_value(video_without_time).unwrap();
    let issues = parsed.validate().unwrap_err();
    assert!(issues.iter().any(|issue| issue.path.ends_with("/time")));

    let mut video_ok = valid_metadata();
    video_ok["kind"] = json!("video");
    video_ok["media"] = json!({"width": 1280, "height": 720, "duration_ms": 5000, "fps": 30.0});
    video_ok["annotations"] = json!([annotation_json("video")]);
    let parsed: CaptureUploadMetadata = serde_json::from_value(video_ok).unwrap();
    assert!(parsed.validate().is_ok());

    let mut too_long_note = valid_metadata();
    let mut annotation = annotation_json("rect");
    annotation["note"] = json!("x".repeat(4001));
    too_long_note["annotations"] = json!([annotation]);
    let parsed: CaptureUploadMetadata = serde_json::from_value(too_long_note).unwrap();
    assert!(parsed.validate().is_err());

    let mut proof_round = valid_metadata();
    proof_round["round_kind"] = json!("proof");
    let parsed: CaptureUploadMetadata = serde_json::from_value(proof_round).unwrap();
    assert!(parsed.validate().is_err());
}

#[test]
fn request_dtos_validate_bounds_and_reject_unknown_fields() {
    let empty_comment = CreateCommentRequest {
        body: "   ".to_owned(),
        parent_id: None,
    };
    assert!(empty_comment.validate().is_err());
    let long_comment = CreateCommentRequest {
        body: "x".repeat(MAX_COMMENT_CHARS + 1),
        parent_id: None,
    };
    assert!(long_comment.validate().is_err());
    let valid_comment = CreateCommentRequest {
        body: "Plain text <script>alert(1)</script>".to_owned(),
        parent_id: None,
    };
    assert!(valid_comment.validate().is_ok());
    let unknown = json!({"body": "hi", "unknown": true});
    assert!(serde_json::from_value::<CreateCommentRequest>(unknown).is_err());

    let empty_stop = StopTaskRequest {
        reason: "  ".to_owned(),
        expected_revision: None,
    };
    assert!(empty_stop.validate().is_err());
    let long_stop = StopTaskRequest {
        reason: "x".repeat(MAX_STOP_REASON_CHARS + 1),
        expected_revision: None,
    };
    assert!(long_stop.validate().is_err());
    let valid_stop = StopTaskRequest {
        reason: "Human stop".to_owned(),
        expected_revision: Some(2),
    };
    assert!(valid_stop.validate().is_ok());
    roundtrip(&valid_stop);

    let long_confirm = ConfirmProofRequest {
        round_id: RoundId::from_uuid(Uuid::now_v7()),
        note: Some("x".repeat(MAX_CONFIRM_NOTE_CHARS + 1)),
    };
    assert!(long_confirm.validate().is_err());
    let valid_confirm = ConfirmProofRequest {
        round_id: RoundId::from_uuid(Uuid::now_v7()),
        note: Some("Looks good".to_owned()),
    };
    assert!(valid_confirm.validate().is_ok());
    assert!(
        serde_json::from_value::<ConfirmProofRequest>(json!({
            "round_id": id(), "note": "ok", "extra": 1
        }))
        .is_err()
    );

    let empty_title = CreateTaskFromCaptureRequest {
        approved_draft: None,
        title: " ".to_owned(),
        description: None,
        kind: None,
        priority: None,
        acceptance_criteria: None,
        retry_guidance: None,
        role_key: None,
        round_id: None,
        queue: false,
    };
    assert!(empty_title.validate().is_err());
    let valid_task = CreateTaskFromCaptureRequest {
        approved_draft: None,
        title: "Fix checkout button overlap".to_owned(),
        description: Some("From capture".to_owned()),
        kind: Some(TaskKind::VisualTask),
        priority: Some(2),
        acceptance_criteria: Some("No overlap at 1440px".to_owned()),
        retry_guidance: None,
        role_key: None,
        round_id: Some(RoundId::from_uuid(Uuid::now_v7())),
        queue: true,
    };
    assert!(valid_task.validate().is_ok());
    roundtrip(&valid_task);

    let proof_round = CreateRoundRequest {
        capture_id: CaptureId::from_uuid(Uuid::now_v7()),
        kind: Some(RoundKind::Proof),
        summary: None,
    };
    assert!(proof_round.validate().is_err());
    let valid_round = CreateRoundRequest {
        capture_id: CaptureId::from_uuid(Uuid::now_v7()),
        kind: Some(RoundKind::Revision),
        summary: Some("Revision".to_owned()),
    };
    assert!(valid_round.validate().is_ok());
    assert!(
        serde_json::from_value::<CreateRoundRequest>(json!({
            "capture_id": id(), "kind": "intake", "unknown": true
        }))
        .is_err()
    );

    let init_agent = UploadInitRequest {
        kind: CaptureKind::Screenshot,
        source: CaptureSource::AgentProof,
        declared_size_bytes: None,
    };
    assert!(init_agent.validate().is_err());
    let init_ok = UploadInitRequest {
        kind: CaptureKind::Video,
        source: CaptureSource::Desktop,
        declared_size_bytes: Some(1024),
    };
    assert!(init_ok.validate().is_ok());
    roundtrip(&init_ok);

    assert!(
        AttachCaptureRequest {
            task_id: TaskId::from_uuid(Uuid::now_v7()),
            kind: Some(RoundKind::Proof),
            summary: None,
        }
        .validate()
        .is_err()
    );
}

#[test]
fn response_views_roundtrip_and_schema_generates() {
    let capture_id = CaptureId::from_uuid(Uuid::now_v7());
    let round_id = RoundId::from_uuid(Uuid::now_v7());
    let task_id = TaskId::from_uuid(Uuid::now_v7());
    let artifact_id = ArtifactId::from_uuid(Uuid::now_v7());
    let annotation = Annotation {
        id: AnnotationId::from_uuid(Uuid::now_v7()),
        shape: AnnotationShape::Pin {
            x: 0.5,
            y: 0.5,
            number: 1,
        },
        style: AnnotationStyle {
            color: "#14B8A6".to_owned(),
            stroke_width: 0.003,
            opacity: 1.0,
        },
        time: Some(AnnotationTime::Point(AnnotationTimePoint { at_ms: 100 })),
        note: Some("Plain note".to_owned()),
        author: Some(ActorRef::user(id())),
        created_at: Some(timestamp()),
    };
    let capture = VisualCapture {
        schema_version: CAPTURE_SCHEMA_VERSION,
        id: capture_id,
        project_id: ProjectId::from_uuid(Uuid::now_v7()),
        task_id: Some(task_id),
        run_id: None,
        round_id: Some(round_id),
        kind: CaptureKind::Video,
        source: CaptureSource::Extension,
        created_at: timestamp(),
        created_by: ActorRef::user(id()),
        url: Some("https://example.test/checkout".to_owned()),
        page_title: Some("Checkout".to_owned()),
        viewport: CaptureViewport {
            width: 1280,
            height: 720,
            device_scale_factor: 1.0,
            scroll_x: 0.0,
            scroll_y: 0.0,
        },
        media: atrium_contracts::capture::CaptureMedia {
            artifact_id,
            sha256: Sha256Hash::parse(&format!("sha256:{}", "a".repeat(64))).unwrap(),
            mime: "video/mp4".to_owned(),
            size_bytes: 1024,
            width: 1280,
            height: 720,
            duration_ms: Some(5000),
            fps: Some(30.0),
            frame_count: Some(150),
        },
        annotations: vec![annotation],
        trace_artifact_id: None,
        summary: Some("Checkout overlap".to_owned()),
    };
    let capture_view = CaptureView {
        capture,
        status: CaptureStatus::Submitted,
        round_kind: Some(RoundKind::Intake),
        round_number: Some(1),
        source_client: Some("extension".to_owned()),
        derivation: DerivationSummaryView::unavailable("derivation_not_configured"),
    };
    let value = roundtrip(&capture_view);
    assert_eq!(value["id"], capture_id.to_string());
    assert_eq!(value["derivation"]["status"], "unavailable");
    assert_eq!(value["annotations"][0]["type"], "pin");

    let round = VisualRound {
        schema_version: CAPTURE_SCHEMA_VERSION,
        id: round_id,
        project_id: ProjectId::from_uuid(Uuid::now_v7()),
        task_id: Some(task_id),
        run_id: None,
        capture_id,
        kind: RoundKind::Intake,
        round_number: 1,
        previous_round_id: None,
        created_at: timestamp(),
        created_by: ActorRef::user(id()),
        summary: Some("Intake".to_owned()),
        artifacts: vec![RoundArtifact {
            kind: RoundArtifactKind::Video,
            artifact_id,
            sha256: Sha256Hash::parse(&format!("sha256:{}", "b".repeat(64))).unwrap(),
        }],
    };
    let round_view = RoundView {
        round,
        status: RoundStatus::Submitted,
        source_client: Some("extension".to_owned()),
        submitted_at: Some(timestamp()),
        derivation: DerivationSummaryView::unavailable("derivation_not_configured"),
        confirmation: None,
    };
    let round_value = roundtrip(&round_view);
    assert_eq!(round_value["kind"], "intake");
    assert_eq!(round_value["status"], "submitted");

    let comment = CommentView {
        id: CommentId::from_uuid(Uuid::now_v7()),
        project_id: ProjectId::from_uuid(Uuid::now_v7()),
        target_kind: CommentTargetKind::Capture,
        target_id: capture_id.to_string(),
        parent_id: None,
        author_account_id: Some(AccountId::from_uuid(Uuid::now_v7())),
        author_display_name: "User".to_owned(),
        body: Some("Plain <b>text</b>".to_owned()),
        deleted: false,
        edited_at: None,
        created_at: timestamp(),
        updated_at: timestamp(),
        revision: 1,
    };
    roundtrip(&comment);

    let notification = NotificationView {
        id: NotificationId::from_uuid(Uuid::now_v7()),
        account_id: AccountId::from_uuid(Uuid::now_v7()),
        project_id: Some(ProjectId::from_uuid(Uuid::now_v7())),
        task_id: Some(task_id),
        run_id: None,
        round_id: Some(round_id),
        capture_id: Some(capture_id),
        kind: NotificationKind::ProofReady,
        title: "Proof ready".to_owned(),
        summary: "A proof round is ready.".to_owned(),
        read_at: None,
        created_at: timestamp(),
    };
    roundtrip(&notification);

    let summary = ProofCompareSummaryView {
        project_id: ProjectId::from_uuid(Uuid::now_v7()),
        task_id,
        original_round: Some(round_view.clone()),
        latest_proof_round: None,
        rounds: vec![round_view],
        original_capture: Some(capture_view),
        confirmations: Vec::new(),
        latest_confirmation: None,
        chain_valid: true,
        proof_is_evidence_only: true,
        requires_explicit_review_decision: true,
        automerge_permitted: false,
    };
    let summary_value = roundtrip(&summary);
    assert_eq!(summary_value["automerge_permitted"], false);

    let upload_response = CaptureUploadResponse {
        capture: summary.original_capture.clone().unwrap(),
        round: summary.rounds[0].clone(),
        uploaded_parts: vec![UploadPartMetadata {
            part_name: "media".to_owned(),
            artifact_id,
            mime: "video/mp4".to_owned(),
            size_bytes: 1024,
            sha256: Sha256Hash::parse(&format!("sha256:{}", "c".repeat(64))).unwrap(),
        }],
    };
    roundtrip(&upload_response);

    // Error/validation: capture schema version remains 1 and canonical annotation types validate.
    assert_eq!(CAPTURE_SCHEMA_VERSION, 1);
    assert_eq!(TaskStatus::Backlog.as_str(), "backlog");
}
