//! Capture/annotation schema v1 round-trip, geometry, timecode and visual-round link tests.

#![allow(clippy::too_many_lines)]

mod common;

use atrium_contracts::Validate;
use atrium_contracts::capture::*;
use atrium_contracts::common::ActorRef;
use atrium_contracts::renderer::LogLevel;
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

fn sample_capture() -> VisualCapture {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/capture_screenshot.json")).unwrap();
    serde_json::from_value(fixture).unwrap()
}

fn sample_style() -> AnnotationStyle {
    AnnotationStyle {
        color: "#14B8A6".to_owned(),
        stroke_width: 0.003,
        opacity: 1.0,
    }
}

fn annotation(shape: AnnotationShape) -> Annotation {
    Annotation {
        id: id(ANNOTATION_ID),
        shape,
        style: sample_style(),
        time: None,
        note: Some("Panel note".to_owned()),
        author: None,
        created_at: None,
    }
}

fn sample_annotation() -> Annotation {
    annotation(AnnotationShape::Rectangle {
        x: 0.1,
        y: 0.1,
        width: 0.2,
        height: 0.2,
    })
}

fn sample_video_capture() -> VisualCapture {
    let mut capture = sample_capture();
    capture.kind = CaptureKind::Video;
    "video/mp4".clone_into(&mut capture.media.mime);
    capture.media.duration_ms = Some(20_000);
    capture.media.fps = Some(30.0);
    capture.media.frame_count = Some(600);
    capture.annotations = vec![Annotation {
        time: Some(AnnotationTime::Point(AnnotationTimePoint { at_ms: 12_000 })),
        ..sample_annotation()
    }];
    capture
}

fn sample_round() -> VisualRound {
    VisualRound {
        schema_version: CAPTURE_SCHEMA_VERSION,
        id: id(ROUND_ID),
        project_id: id(PROJECT_ID),
        task_id: Some(id(TASK_ID)),
        run_id: None,
        capture_id: id(CAPTURE_ID),
        kind: RoundKind::Intake,
        round_number: 1,
        previous_round_id: None,
        created_at: ts(CREATED_AT),
        created_by: ActorRef::user(ACCOUNT_ID),
        summary: Some("Original intake".to_owned()),
        artifacts: vec![RoundArtifact {
            kind: RoundArtifactKind::AnnotatedPng,
            artifact_id: id(ARTIFACT_ID),
            sha256: hash(HASH),
        }],
    }
}

#[test]
fn capture_screenshot_golden_fixture() {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/capture_screenshot.json")).unwrap();
    let capture: VisualCapture = serde_json::from_value(fixture.clone()).unwrap();
    assert_eq!(capture.schema_version, CAPTURE_SCHEMA_VERSION);
    assert_eq!(capture.id.to_string(), CAPTURE_ID);
    assert!(capture.task_id.is_none());
    assert!(capture.run_id.is_none());
    assert!(capture.media.duration_ms.is_none());
    assert_eq!(capture.annotations, [] as [atrium_contracts::Annotation; 0]);
    assert!(capture.validate().is_ok());
    assert_eq!(serde_json::to_value(&capture).unwrap(), fixture);
    roundtrip(&capture);

    let mut extra = fixture;
    extra["unknown_field"] = json!(true);
    assert!(serde_json::from_value::<VisualCapture>(extra).is_err());
}

#[test]
fn annotation_shapes_flatten_and_roundtrip() {
    let shapes = [
        AnnotationShape::Rectangle {
            x: 0.1,
            y: 0.2,
            width: 0.3,
            height: 0.4,
        },
        AnnotationShape::Ellipse {
            x: 0.1,
            y: 0.2,
            width: 0.3,
            height: 0.4,
        },
        AnnotationShape::Arrow {
            from: Point { x: 0.1, y: 0.2 },
            to: Point { x: 0.9, y: 0.8 },
        },
        AnnotationShape::Freehand {
            points: vec![Point { x: 0.1, y: 0.1 }, Point { x: 0.5, y: 0.5 }],
            closed: false,
        },
        AnnotationShape::Pin {
            x: 0.5,
            y: 0.5,
            number: 1,
        },
    ];
    let expected_types = ["rectangle", "ellipse", "arrow", "freehand", "pin"];
    for (shape, expected_type) in shapes.into_iter().zip(expected_types) {
        let annotation = annotation(shape);
        assert!(annotation.validate().is_ok(), "{expected_type}");
        roundtrip(&annotation);
        let value = serde_json::to_value(&annotation).unwrap();
        assert_eq!(value["type"], expected_type);
        assert_eq!(value["id"], ANNOTATION_ID);
        assert!(value.get("shape").is_none(), "shape must be flattened");
        assert_eq!(value["style"]["color"], "#14B8A6");
        assert_eq!(value["note"], "Panel note");
    }

    let rectangle = serde_json::to_value(annotation(AnnotationShape::Rectangle {
        x: 0.1,
        y: 0.2,
        width: 0.3,
        height: 0.4,
    }))
    .unwrap();
    assert_eq!(rectangle["x"], 0.1);
    assert_eq!(rectangle["width"], 0.3);

    let invalid_shape = json!({
        "id": ANNOTATION_ID,
        "type": "triangle",
        "style": {"color": "#000000", "stroke_width": 0.01, "opacity": 1.0}
    });
    assert!(serde_json::from_value::<Annotation>(invalid_shape).is_err());

    let missing_geometry = json!({
        "id": ANNOTATION_ID,
        "type": "rectangle",
        "x": 0.1,
        "y": 0.1,
        "width": 0.2,
        "style": {"color": "#000000", "stroke_width": 0.01, "opacity": 1.0}
    });
    assert!(serde_json::from_value::<Annotation>(missing_geometry).is_err());

    let missing_style = json!({
        "id": ANNOTATION_ID,
        "type": "pin",
        "x": 0.5,
        "y": 0.5,
        "number": 1
    });
    assert!(serde_json::from_value::<Annotation>(missing_style).is_err());
}

#[test]
fn capture_coordinate_and_shape_validation() {
    let mut capture = sample_capture();
    capture.annotations = vec![
        Annotation {
            id: id(ANNOTATION_ID),
            ..annotation(AnnotationShape::Rectangle {
                x: -0.1,
                y: 1.2,
                width: 0.5,
                height: 0.0,
            })
        },
        Annotation {
            id: id(SECOND_EVENT_ID),
            ..annotation(AnnotationShape::Rectangle {
                x: 0.8,
                y: 0.8,
                width: 0.5,
                height: 0.5,
            })
        },
    ];
    let issues = capture.validate().unwrap_err();
    let paths: Vec<&str> = issues.iter().map(|issue| issue.path.as_str()).collect();
    assert!(paths.contains(&"/annotations/0/x"));
    assert!(paths.contains(&"/annotations/0/y"));
    assert!(paths.contains(&"/annotations/0/height"));
    assert!(paths.contains(&"/annotations/1/width"));
    assert!(
        issues
            .iter()
            .filter(|issue| issue.code == "invalid_coordinate")
            .count()
            >= 4
    );

    let mut nan_capture = sample_capture();
    nan_capture.annotations = vec![annotation(AnnotationShape::Ellipse {
        x: 0.1,
        y: 0.1,
        width: f64::NAN,
        height: 0.2,
    })];
    assert!(
        nan_capture
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/annotations/0/width" && issue.code == "invalid_coordinate")
    );

    let arrow = annotation(AnnotationShape::Arrow {
        from: Point { x: 0.0, y: 0.0 },
        to: Point { x: 1.5, y: 0.5 },
    });
    assert!(
        arrow
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/to/x")
    );

    let short_freehand = annotation(AnnotationShape::Freehand {
        points: vec![Point { x: 0.5, y: 0.5 }],
        closed: true,
    });
    assert!(
        short_freehand
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/points" && issue.code == "too_short")
    );

    let long_freehand = annotation(AnnotationShape::Freehand {
        points: vec![Point { x: 0.5, y: 0.5 }; MAX_FREEHAND_POINTS + 1],
        closed: false,
    });
    assert!(
        long_freehand
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/points" && issue.code == "too_long")
    );

    let zero_pin = annotation(AnnotationShape::Pin {
        x: 0.5,
        y: 0.5,
        number: 0,
    });
    assert!(
        zero_pin
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/number")
    );

    let mut pins = sample_capture();
    pins.annotations = vec![
        Annotation {
            id: id(ANNOTATION_ID),
            ..annotation(AnnotationShape::Pin {
                x: 0.1,
                y: 0.1,
                number: 1,
            })
        },
        Annotation {
            id: id(SECOND_EVENT_ID),
            ..annotation(AnnotationShape::Pin {
                x: 0.2,
                y: 0.2,
                number: 3,
            })
        },
    ];
    assert!(
        pins.validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/annotations")
    );

    let mut duplicate_ids = sample_capture();
    duplicate_ids.annotations = vec![sample_annotation(), sample_annotation()];
    assert!(
        duplicate_ids
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/annotations/1/id" && issue.code == "duplicate")
    );
}

#[test]
fn annotation_style_note_and_capture_metadata_validation() {
    let mut capture = sample_capture();
    capture.annotations = vec![Annotation {
        style: AnnotationStyle {
            color: "red".to_owned(),
            stroke_width: 0.0,
            opacity: 1.5,
        },
        note: Some("x".repeat(MAX_CAPTURE_NOTE_CHARS + 1)),
        ..sample_annotation()
    }];
    let issues = capture.validate().unwrap_err();
    let paths: Vec<&str> = issues.iter().map(|issue| issue.path.as_str()).collect();
    assert!(paths.contains(&"/annotations/0/style/color"));
    assert!(paths.contains(&"/annotations/0/style/stroke_width"));
    assert!(paths.contains(&"/annotations/0/style/opacity"));
    assert!(paths.contains(&"/annotations/0/note"));

    let mut bad_metadata = sample_capture();
    bad_metadata.schema_version = 2;
    bad_metadata.url = Some("ftp://example.test/page".to_owned());
    bad_metadata.page_title = Some("x".repeat(1001));
    bad_metadata.summary = Some("x".repeat(MAX_CAPTURE_NOTE_CHARS + 1));
    bad_metadata.viewport.width = 0;
    bad_metadata.viewport.device_scale_factor = 0.0;
    bad_metadata.viewport.scroll_x = -1.0;
    bad_metadata.media.width = 0;
    bad_metadata.media.height = 0;
    bad_metadata.media.size_bytes = 0;
    bad_metadata.media.mime = "Image/PNG".to_owned();
    bad_metadata.media.duration_ms = Some(100);
    let issues = bad_metadata.validate().unwrap_err();
    let paths: Vec<&str> = issues.iter().map(|issue| issue.path.as_str()).collect();
    for expected in [
        "/schema_version",
        "/url",
        "/page_title",
        "/summary",
        "/viewport/width",
        "/viewport/device_scale_factor",
        "/viewport/scroll_x",
        "/media/width",
        "/media/height",
        "/media/size_bytes",
        "/media/mime",
        "/media/duration_ms",
    ] {
        assert!(paths.contains(&expected), "missing issue at {expected}");
    }

    let mut wrong_mime = sample_capture();
    wrong_mime.media.mime = "video/mp4".to_owned();
    assert!(
        wrong_mime
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/media/mime")
    );
}

#[test]
fn video_timecode_validation() {
    let video = sample_video_capture();
    assert!(video.validate().is_ok());

    let mut range = video.clone();
    range.annotations[0].time = Some(AnnotationTime::Range(AnnotationTimeRange {
        start_ms: 12_000,
        end_ms: 15_500,
    }));
    assert!(range.validate().is_ok());

    let mut missing_time = video.clone();
    missing_time.annotations[0].time = None;
    assert!(
        missing_time
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/annotations/0/time" && issue.code == "required")
    );

    let mut bad_range = video.clone();
    bad_range.annotations[0].time = Some(AnnotationTime::Range(AnnotationTimeRange {
        start_ms: 15_500,
        end_ms: 12_000,
    }));
    assert!(
        bad_range
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/annotations/0/time/end_ms")
    );

    let mut beyond_duration = video.clone();
    beyond_duration.annotations[0].time =
        Some(AnnotationTime::Point(AnnotationTimePoint { at_ms: 20_001 }));
    assert!(
        beyond_duration
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/annotations/0/time")
    );

    let mut missing_duration = video.clone();
    missing_duration.media.duration_ms = None;
    assert!(
        missing_duration
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/media/duration_ms" && issue.code == "required")
    );

    let mut wrong_video_mime = video.clone();
    wrong_video_mime.media.mime = "image/png".to_owned();
    assert!(
        wrong_video_mime
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/media/mime")
    );

    let mut non_video_time = sample_capture();
    non_video_time.annotations = vec![Annotation {
        time: Some(AnnotationTime::Point(AnnotationTimePoint { at_ms: 1000 })),
        ..sample_annotation()
    }];
    assert!(
        non_video_time
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/annotations/0/time")
    );

    let mut bad_fps = video;
    bad_fps.media.fps = Some(0.0);
    bad_fps.media.frame_count = Some(0);
    let paths: Vec<String> = bad_fps
        .validate()
        .unwrap_err()
        .into_iter()
        .map(|issue| issue.path)
        .collect();
    assert!(paths.contains(&"/media/fps".to_owned()));
    assert!(paths.contains(&"/media/frame_count".to_owned()));

    let time_value = serde_json::to_value(AnnotationTime::Range(AnnotationTimeRange {
        start_ms: 12_000,
        end_ms: 15_500,
    }))
    .unwrap();
    assert_eq!(time_value, json!({"start_ms": 12000, "end_ms": 15500}));
    let point_value =
        serde_json::to_value(AnnotationTime::Point(AnnotationTimePoint { at_ms: 12_000 })).unwrap();
    assert_eq!(point_value, json!({"at_ms": 12000}));
}

#[test]
fn trace_capture_and_trace_document() {
    let mut trace = sample_capture();
    trace.kind = CaptureKind::Trace;
    assert!(
        trace
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/trace_artifact_id" && issue.code == "required")
    );
    trace.trace_artifact_id = Some(id(ARTIFACT_ID));
    assert!(trace.validate().is_ok());

    let mut trace_json = trace.clone();
    trace_json.trace_artifact_id = None;
    trace_json.media.mime = "application/json".to_owned();
    assert!(trace_json.validate().is_ok());

    let document = TraceDocument {
        version: 1,
        console: vec![TraceConsoleEntry {
            level: LogLevel::Info,
            timestamp_ms: 100,
            message: "console message".to_owned(),
        }],
        network: vec![TraceNetworkEntry {
            method: "GET".to_owned(),
            url: "https://example.test/checkout".to_owned(),
            status: Some(200),
            duration_ms: Some(42),
        }],
        actions: vec![TraceActionEntry {
            kind: TraceActionKind::Click,
            timestamp_ms: 150,
            target: Some("#checkout-button".to_owned()),
        }],
    };
    assert!(document.validate().is_ok());
    roundtrip(&document);
    let value = serde_json::to_value(&document).unwrap();
    assert!(value["actions"][0].get("text").is_none());
    assert!(value["network"][0].get("headers").is_none());

    let bad = TraceDocument {
        version: 2,
        console: Vec::new(),
        network: vec![TraceNetworkEntry {
            method: "get".to_owned(),
            url: "file:///etc/passwd".to_owned(),
            status: None,
            duration_ms: None,
        }],
        actions: Vec::new(),
    };
    let paths: Vec<String> = bad
        .validate()
        .unwrap_err()
        .into_iter()
        .map(|i| i.path)
        .collect();
    assert!(paths.contains(&"/version".to_owned()));
    assert!(paths.contains(&"/network/0/method".to_owned()));
    assert!(paths.contains(&"/network/0/url".to_owned()));

    let mut extra = serde_json::to_value(&document).unwrap();
    extra["extra"] = json!(true);
    assert!(serde_json::from_value::<TraceDocument>(extra).is_err());

    let mut extra_capture = serde_json::to_value(sample_capture()).unwrap();
    extra_capture["annotations"] = json!([]);
    assert!(serde_json::from_value::<VisualCapture>(extra_capture).is_ok());
}

#[test]
fn visual_round_validation_and_links() {
    let round = sample_round();
    assert!(round.validate().is_ok());
    roundtrip(&round);
    let value = serde_json::to_value(&round).unwrap();
    assert_eq!(value["kind"], "intake");
    assert_eq!(value["artifacts"][0]["kind"], "annotated_png");

    let capture = sample_capture();
    let mut linked_round = round.clone();
    linked_round.capture_id = capture.id;
    assert!(linked_round.validate_links(&capture).is_ok());

    let mut wrong_project = linked_round.clone();
    wrong_project.project_id = id(ACCOUNT2_ID);
    assert!(
        wrong_project
            .validate_links(&capture)
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/project_id")
    );
    let mut wrong_capture = linked_round.clone();
    wrong_capture.capture_id = id(SECOND_EVENT_ID);
    assert!(
        wrong_capture
            .validate_links(&capture)
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/capture_id")
    );

    let mut proof_without_run = round.clone();
    proof_without_run.kind = RoundKind::Proof;
    let issues = proof_without_run.validate().unwrap_err();
    assert!(
        issues
            .iter()
            .any(|issue| issue.path == "/run_id" && issue.code == "required")
    );

    let mut bad_round = round;
    bad_round.schema_version = 2;
    bad_round.round_number = 0;
    bad_round.previous_round_id = Some(bad_round.id);
    bad_round.summary = Some("x".repeat(MAX_CAPTURE_NOTE_CHARS + 1));
    let paths: Vec<String> = bad_round
        .validate()
        .unwrap_err()
        .into_iter()
        .map(|issue| issue.path)
        .collect();
    let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
    assert!(paths.contains(&"/schema_version"));
    assert!(paths.contains(&"/round_number"));
    assert!(paths.contains(&"/previous_round_id"));
    assert!(paths.contains(&"/summary"));

    let mut extra = serde_json::to_value(&linked_round).unwrap();
    extra["extra"] = json!(true);
    assert!(serde_json::from_value::<VisualRound>(extra).is_err());

    let mut strict_point = serde_json::to_value(Point { x: 0.5, y: 0.5 }).unwrap();
    strict_point["extra"] = json!(true);
    assert!(serde_json::from_value::<Point>(strict_point).is_err());

    let mut strict_style = serde_json::to_value(sample_style()).unwrap();
    strict_style["extra"] = json!(true);
    assert!(serde_json::from_value::<AnnotationStyle>(strict_style).is_err());
}
