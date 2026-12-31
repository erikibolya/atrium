//! P5-06 additive proof contracts: strict request validation, fixtures, `JsonSchema` generation
//! and event payload checks (no database).

#![allow(
    clippy::assert_is_empty,
    clippy::cloned_ref_to_slice_refs,
    clippy::needless_pass_by_value,
    clippy::too_many_lines
)]

use atrium_contracts::capture::{
    AnnotationShape, AnnotationStyle, AnnotationTime, AnnotationTimePoint, AnnotationTimeRange,
    CAPTURE_SCHEMA_VERSION, CaptureKind, RoundArtifactKind,
};
use atrium_contracts::ids::{
    AnnotationId, ArtifactId, CaptureId, ProjectId, RoundId, RunId, Sha256Hash, TaskId,
};
use atrium_contracts::proof::*;
use atrium_contracts::validation::Validate;
use serde_json::{Value, json};

fn uuid() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let value = NEXT.fetch_add(1, Ordering::SeqCst);
    format!("0193b7a2-5c1e-7f30-9a44-{value:012x}")
}

fn annotation_json(shape: Value, note: Option<&str>) -> Value {
    let mut object = json!({
        "id": uuid(),
        "style": {"color": "#14B8A6", "stroke_width": 0.003, "opacity": 1.0}
    });
    if let (Some(target), Some(source)) = (object.as_object_mut(), shape.as_object()) {
        for (key, value) in source {
            target.insert(key.clone(), value.clone());
        }
    }
    if let Some(note) = note {
        object["note"] = json!(note);
    }
    object
}

fn valid_metadata() -> Value {
    json!({
        "schema_version": 1,
        "summary": "Proof screenshot and trace",
        "annotations": [
            annotation_json(json!({"type": "rectangle", "x": 0.1, "y": 0.2, "width": 0.3, "height": 0.4}), Some("Fixed spacing")),
            annotation_json(json!({"type": "pin", "x": 0.5, "y": 0.6, "number": 1}), Some("Checked"))
        ],
        "artifacts": [
            {"kind": "screenshot", "part_name": "artifact_0", "filename": "proof.png", "sha256": format!("sha256:{}", "a".repeat(64)), "size_bytes": 1234, "mime": "image/png"},
            {"kind": "trace", "part_name": "artifact_1", "filename": "trace.json"}
        ],
        "source_client": "worker"
    })
}

fn round_view_json() -> Value {
    json!({
        "schema_version": 1,
        "id": uuid(),
        "project_id": uuid(),
        "task_id": uuid(),
        "run_id": uuid(),
        "capture_id": uuid(),
        "kind": "proof",
        "round_number": 2,
        "previous_round_id": uuid(),
        "created_at": "2026-12-15T12:34:56.789Z",
        "created_by": {"kind": "worker", "id": uuid()},
        "summary": "Proof attached",
        "artifacts": [{"kind": "screenshot", "artifact_id": uuid(), "sha256": format!("sha256:{}", "b".repeat(64))}],
        "status": "submitted",
        "source_client": "worker",
        "submitted_at": "2026-12-15T12:34:56.789Z"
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
fn proof_upload_metadata_roundtrip_strict_validation_and_schema() {
    let metadata: ProofRoundUploadMetadata =
        serde_json::from_value(valid_metadata()).expect("valid metadata");
    assert!(metadata.validate().is_ok());
    roundtrip(&metadata);

    let schema =
        serde_json::to_string(&schemars::schema_for!(ProofRoundUploadMetadata)).expect("schema");
    assert!(schema.contains("part_name"));
    assert!(schema.contains("capture_id"));
    assert!(schema.contains("proof round"));

    let mut unknown = valid_metadata();
    unknown["unknown_field"] = json!(true);
    assert!(serde_json::from_value::<ProofRoundUploadMetadata>(unknown).is_err());

    let mut bad_version = valid_metadata();
    bad_version["schema_version"] = json!(2);
    let parsed: ProofRoundUploadMetadata = serde_json::from_value(bad_version).unwrap();
    assert!(parsed.validate().is_err());

    let mut no_artifacts = valid_metadata();
    no_artifacts["artifacts"] = json!([]);
    let parsed: ProofRoundUploadMetadata = serde_json::from_value(no_artifacts).unwrap();
    let issues = parsed.validate().unwrap_err();
    assert!(
        issues
            .iter()
            .any(|issue| issue.path == "/artifacts" && issue.code == "required")
    );

    let mut duplicate_part = valid_metadata();
    duplicate_part["artifacts"] = json!([
        {"kind": "screenshot", "part_name": "artifact_0"},
        {"kind": "contact_sheet", "part_name": "artifact_0"}
    ]);
    let parsed: ProofRoundUploadMetadata = serde_json::from_value(duplicate_part).unwrap();
    let issues = parsed.validate().unwrap_err();
    assert!(issues.iter().any(|issue| issue.code == "duplicate"));

    let mut traversal_name = valid_metadata();
    traversal_name["artifacts"][0]["filename"] = json!("../evil.png");
    let parsed: ProofRoundUploadMetadata = serde_json::from_value(traversal_name).unwrap();
    assert!(parsed.validate().is_err());

    let mut bad_part = valid_metadata();
    bad_part["artifacts"][0]["part_name"] = json!("Artifact-0");
    let parsed: ProofRoundUploadMetadata = serde_json::from_value(bad_part).unwrap();
    assert!(parsed.validate().is_err());

    let mut zero_size = valid_metadata();
    zero_size["artifacts"][0]["size_bytes"] = json!(0);
    let parsed: ProofRoundUploadMetadata = serde_json::from_value(zero_size).unwrap();
    assert!(parsed.validate().is_err());

    let mut too_many = valid_metadata();
    too_many["artifacts"] = json!(
        (0..=MAX_PROOF_ARTIFACTS)
            .map(|index| json!({"kind": "screenshot", "part_name": format!("artifact_{index}")}))
            .collect::<Vec<_>>()
    );
    let parsed: ProofRoundUploadMetadata = serde_json::from_value(too_many).unwrap();
    assert!(parsed.validate().is_err());

    let mut too_long_summary = valid_metadata();
    too_long_summary["summary"] = json!("x".repeat(4001));
    let parsed: ProofRoundUploadMetadata = serde_json::from_value(too_long_summary).unwrap();
    assert!(parsed.validate().is_err());

    let mut bad_pins = valid_metadata();
    bad_pins["annotations"] = json!([annotation_json(
        json!({"type": "pin", "x": 0.5, "y": 0.5, "number": 2}),
        None
    )]);
    let parsed: ProofRoundUploadMetadata = serde_json::from_value(bad_pins).unwrap();
    assert!(parsed.validate().is_err());
    let _ = RoundArtifactKind::Screenshot;
}

#[test]
fn proof_annotation_validation_uses_the_proof_timeline() {
    let metadata: ProofRoundUploadMetadata =
        serde_json::from_value(valid_metadata()).expect("valid metadata");
    assert!(
        proof_annotation_issues(&metadata.annotations, CaptureKind::Screenshot, None).is_empty()
    );

    // Timecodes are invalid on screenshot proofs.
    let mut with_time = metadata.annotations[0].clone();
    with_time.time = Some(AnnotationTime::Point(AnnotationTimePoint { at_ms: 100 }));
    let issues = proof_annotation_issues(&[with_time], CaptureKind::Screenshot, None);
    assert!(
        issues
            .iter()
            .any(|issue| issue.path == "/annotations/0/time")
    );

    // Untimed round notes remain valid alongside timed annotations.
    let video_annotation = atrium_contracts::capture::Annotation {
        id: AnnotationId::parse(&uuid()).unwrap(),
        shape: AnnotationShape::Pin {
            x: 0.5,
            y: 0.5,
            number: 1,
        },
        style: AnnotationStyle {
            color: "#000000".to_owned(),
            stroke_width: 0.01,
            opacity: 1.0,
        },
        time: None,
        note: Some("marker".to_owned()),
        author: None,
        created_at: None,
    };
    let issues = proof_annotation_issues(
        std::slice::from_ref(&video_annotation),
        CaptureKind::Video,
        None,
    );
    assert!(issues.is_empty());
    let mut zero = video_annotation.clone();
    zero.time = Some(AnnotationTime::Point(AnnotationTimePoint { at_ms: 0 }));
    for duration in [None, Some(0)] {
        assert!(
            !proof_annotation_issues(std::slice::from_ref(&zero), CaptureKind::Video, duration)
                .is_empty()
        );
    }
    let mut ok_video = video_annotation;
    ok_video.time = Some(AnnotationTime::Range(AnnotationTimeRange {
        start_ms: 100,
        end_ms: 400,
    }));
    assert!(
        proof_annotation_issues(
            std::slice::from_ref(&ok_video),
            CaptureKind::Video,
            Some(400)
        )
        .is_empty()
    );
    let mut outside = ok_video;
    outside.time = Some(AnnotationTime::Range(AnnotationTimeRange {
        start_ms: 900,
        end_ms: 1200,
    }));
    let issues = proof_annotation_issues(&[outside], CaptureKind::Video, Some(1000));
    assert!(
        issues
            .iter()
            .any(|issue| issue.path == "/annotations/0/time")
    );

    let mut out_of_bounds = metadata.annotations[0].clone();
    if let AnnotationShape::Rectangle { width, .. } = &mut out_of_bounds.shape {
        *width = 1.5;
    }
    let issues = proof_annotation_issues(&[out_of_bounds], CaptureKind::Screenshot, None);
    assert!(issues.iter().any(|issue| issue.path.contains("/width")));
}

#[test]
fn proof_responses_and_compare_fixture_roundtrip() {
    let response_value = json!({
        "round": round_view_json(),
        "artifacts": [
            {
                "kind": "screenshot",
                "artifact_id": uuid(),
                "sha256": format!("sha256:{}", "c".repeat(64)),
                "filename": "proof.png",
                "mime": "image/png",
                "size_bytes": 1234,
                "width": 640,
                "height": 480,
                "available": true
            }
        ],
        "annotations": [
            annotation_json(json!({"type": "rectangle", "x": 0.1, "y": 0.2, "width": 0.3, "height": 0.4}), Some("Fixed"))
        ],
        "proof_is_evidence_only": true,
        "requires_explicit_review_decision": true,
        "automerge_permitted": false
    });
    let response: ProofRoundUploadResponse =
        serde_json::from_value(response_value).expect("response fixture");
    assert_eq!(
        response.round.round.kind,
        atrium_contracts::capture::RoundKind::Proof
    );
    assert_eq!(response.round.round.round_number, 2);
    assert_eq!(response.artifacts.len(), 1);
    assert!(response.artifacts[0].available);
    assert!(response.proof_is_evidence_only);
    assert!(!response.automerge_permitted);
    roundtrip(&response);

    let unsupported = ProofRoundUploadResponse {
        round: response.round.clone(),
        artifacts: response.artifacts.clone(),
        annotations: response.annotations.clone(),
        proof_is_evidence_only: false,
        requires_explicit_review_decision: true,
        automerge_permitted: false,
    };
    let _ = unsupported;

    let compare_value = json!({
        "project_id": uuid(),
        "task_id": uuid(),
        "task": {
            "id": uuid(),
            "project_id": uuid(),
            "title": "Checkout footer",
            "kind": "visual_task",
            "status": "review",
            "priority": 1,
            "revision": 3
        },
        "rounds": [],
        "annotation_diff": {
            "original_count": 1,
            "proof_count": 1,
            "added_notes": ["Fixed"],
            "removed_notes": [],
            "persisting_notes": [],
            "truncated": false
        },
        "proof_is_evidence_only": true,
        "requires_explicit_review_decision": true,
        "automerge_permitted": false,
        "chain_valid": true,
        "latest_proof_is_latest_round": true,
        "latest_proof_confirmed": false,
        "needs_confirmation": true,
        "has_original": true,
        "has_proof": true,
        "revision": 3,
        "generated_at": "2026-12-15T12:34:56.789Z"
    });
    let compare: VisualProofCompareView =
        serde_json::from_value(compare_value).expect("compare fixture");
    assert!(compare.proof_is_evidence_only);
    assert!(compare.needs_confirmation);
    assert!(!compare.automerge_permitted);
    assert_eq!(
        compare.annotation_diff.added_notes,
        vec!["Fixed".to_owned()]
    );
    let summary = compare.summary();
    assert_eq!(summary.task_id, compare.task_id);
    assert!(summary.proof_is_evidence_only);
    roundtrip(&compare);

    let schema =
        serde_json::to_string(&schemars::schema_for!(VisualProofCompareView)).expect("schema");
    for field in [
        "proof_is_evidence_only",
        "proof_annotations",
        "annotation_diff",
        "needs_attention",
        "latest_confirmation",
        "proof_artifacts",
    ] {
        assert!(schema.contains(field), "schema missing {field}");
    }
    let project_schema =
        serde_json::to_string(&schemars::schema_for!(VisualProofProjectView)).expect("schema");
    assert!(project_schema.contains("items"));
    assert!(project_schema.contains("latest_proof_round_id"));
    let artifact_schema =
        serde_json::to_string(&schemars::schema_for!(ProofArtifactView)).expect("schema");
    assert!(artifact_schema.contains("available"));
}

#[test]
fn proof_event_payloads_are_strict_and_bounded() {
    let task_id = TaskId::parse(&uuid()).unwrap();
    let run_id = RunId::parse(&uuid()).unwrap();
    let round_id = RoundId::parse(&uuid()).unwrap();
    let capture_id = CaptureId::parse(&uuid()).unwrap();
    let payload = ProofRoundCreatedPayload {
        task_id,
        run_id,
        round_id,
        capture_id,
        round_number: 2,
        artifact_count: 1,
        annotation_count: 1,
        chain_valid: true,
    };
    assert!(payload.validate().is_ok());
    let value = serde_json::to_value(&payload).unwrap();
    let parsed: ProofRoundCreatedPayload = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(parsed, payload);
    let mut extra = value;
    extra["unknown"] = json!(true);
    assert!(serde_json::from_value::<ProofRoundCreatedPayload>(extra).is_err());

    let mut zero = payload.clone();
    zero.round_number = 0;
    assert!(zero.validate().is_err());
    let mut no_artifacts = payload;
    no_artifacts.artifact_count = 0;
    assert!(no_artifacts.validate().is_err());

    let evidence = ProofRoundRunEvidencePayload {
        round_id,
        round_number: 2,
        capture_id,
        artifact_ids: vec![ArtifactId::parse(&uuid()).unwrap()],
        annotation_count: 0,
        summary: Some("Proof uploaded".to_owned()),
    };
    assert!(evidence.validate().is_ok());
    let parsed: ProofRoundRunEvidencePayload =
        serde_json::from_value(serde_json::to_value(&evidence).unwrap()).unwrap();
    assert_eq!(parsed, evidence);
    let mut long_summary = evidence;
    long_summary.summary = Some("x".repeat(4001));
    assert!(long_summary.validate().is_err());
    assert_eq!(CAPTURE_SCHEMA_VERSION, 1);
    let _ = ProjectId::parse(&uuid()).unwrap();
    let _ = Sha256Hash::parse(&format!("sha256:{}", "d".repeat(64))).unwrap();
    let _: Option<ProofConfirmationPayload> = None;
}
