//! Renderer adapter protocol v1 NDJSON, manifest validation and error class tests.

#![allow(clippy::too_many_lines)]

mod common;

use atrium_contracts::Validate;
use atrium_contracts::domain::ProtocolFailureClass;
use atrium_contracts::renderer::*;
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

fn sample_request() -> RenderRequest {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/render_request.json")).unwrap();
    serde_json::from_value(fixture).unwrap()
}

fn sample_manifest() -> RenderManifest {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/render_manifest.json")).unwrap();
    serde_json::from_value(fixture).unwrap()
}

#[test]
fn render_request_fixture_roundtrip_and_strictness() {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/render_request.json")).unwrap();
    let request: RenderRequest = serde_json::from_value(fixture.clone()).unwrap();
    assert_eq!(request.protocol_version, RENDERER_PROTOCOL_VERSION);
    assert_eq!(request.adapter, RendererAdapter::StaticHtml);
    assert_eq!(request.action, RenderAction::Render);
    assert!(request.validate().is_ok());
    assert_eq!(serde_json::to_value(&request).unwrap(), fixture);
    roundtrip(&request);
    assert_eq!(RenderLimits::default(), request.limits);

    assert_eq!(
        serde_json::to_value(RendererAdapter::StaticHtml).unwrap(),
        "static-html"
    );
    assert_eq!(
        serde_json::to_value(RendererAdapter::PlaywrightWeb).unwrap(),
        "playwright-web"
    );
    assert_eq!(
        serde_json::to_value(RendererAdapter::BlazorStatic).unwrap(),
        "blazor-static"
    );
    assert_eq!(
        serde_json::to_value(RenderAction::Validate).unwrap(),
        "validate"
    );
    assert_eq!(
        serde_json::to_value(RenderPhase::Normalize).unwrap(),
        "normalize"
    );

    let mut extra = fixture.clone();
    extra["unknown"] = json!(true);
    assert!(serde_json::from_value::<RenderRequest>(extra).is_err());

    let mut extra_variant = fixture.clone();
    extra_variant["variants"][0]["unknown"] = json!(true);
    assert!(serde_json::from_value::<RenderRequest>(extra_variant).is_err());

    let mut extra_limits = fixture.clone();
    extra_limits["limits"]["unknown"] = json!(true);
    assert!(serde_json::from_value::<RenderRequest>(extra_limits).is_err());
}

#[test]
fn render_request_validation_rejects_bad_viewports_paths_and_variants() {
    let viewport = Viewport {
        width: 239,
        height: 7681,
        device_scale_factor: f64::NAN,
    };
    let issues = viewport.validate().unwrap_err();
    let paths: Vec<&str> = issues.iter().map(|issue| issue.path.as_str()).collect();
    assert_eq!(paths, vec!["/device_scale_factor", "/height", "/width"]);

    let good = Viewport {
        width: 240,
        height: 7680,
        device_scale_factor: 8.0,
    };
    assert!(good.validate().is_ok());
    assert!(
        Viewport {
            width: 1440,
            height: 900,
            device_scale_factor: f64::INFINITY,
        }
        .validate()
        .is_err()
    );

    let mut request = sample_request();
    request.protocol_version = 2;
    request.project.source_dir = "../escape".to_owned();
    request.project.source_commit = String::new();
    request.output_dir = "/absolute".to_owned();
    request.variants[0].viewport.width = 100;
    request.variants.push(RenderVariantRequest {
        id: "desktop".to_owned(),
        name: "Duplicate".to_owned(),
        viewport: Viewport {
            width: 1440,
            height: 900,
            device_scale_factor: 1.0,
        },
        route: Some("no-slash".to_owned()),
        theme: None,
    });
    request.limits.max_artifact_bytes = request.limits.max_total_artifact_bytes + 1;
    let issues = request.validate().unwrap_err();
    let paths: Vec<&str> = issues.iter().map(|issue| issue.path.as_str()).collect();
    assert!(paths.contains(&"/protocol_version"));
    assert!(paths.contains(&"/project/source_dir"));
    assert!(paths.contains(&"/project/source_commit"));
    assert!(paths.contains(&"/output_dir"));
    assert!(paths.contains(&"/variants/0/viewport/width"));
    assert!(paths.contains(&"/variants/1/id"));
    assert!(paths.contains(&"/variants/1/route"));
    assert!(paths.contains(&"/limits/max_artifact_bytes"));

    let mut empty_variants = sample_request();
    empty_variants.variants.clear();
    assert!(
        empty_variants
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/variants" && issue.code == "required")
    );
    let mut zero_limits = sample_request();
    zero_limits.limits.wall_timeout_ms = 0;
    assert!(
        zero_limits
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/limits/wall_timeout_ms")
    );
}

#[test]
fn renderer_error_code_classification_table() {
    let expected = [
        (
            RendererErrorCode::ToolchainMissing,
            "toolchain_missing",
            ProtocolFailureClass::Infrastructure,
        ),
        (
            RendererErrorCode::ToolchainMismatch,
            "toolchain_mismatch",
            ProtocolFailureClass::Infrastructure,
        ),
        (
            RendererErrorCode::SandboxUnavailable,
            "sandbox_unavailable",
            ProtocolFailureClass::Infrastructure,
        ),
        (
            RendererErrorCode::SandboxStartFailed,
            "sandbox_start_failed",
            ProtocolFailureClass::Infrastructure,
        ),
        (
            RendererErrorCode::SandboxLimitExceeded,
            "sandbox_limit_exceeded",
            ProtocolFailureClass::Infrastructure,
        ),
        (
            RendererErrorCode::Timeout,
            "timeout",
            ProtocolFailureClass::Infrastructure,
        ),
        (
            RendererErrorCode::Oom,
            "oom",
            ProtocolFailureClass::Infrastructure,
        ),
        (
            RendererErrorCode::OutputLimit,
            "output_limit",
            ProtocolFailureClass::Infrastructure,
        ),
        (
            RendererErrorCode::RendererCrash,
            "renderer_crash",
            ProtocolFailureClass::Infrastructure,
        ),
        (
            RendererErrorCode::ProtocolError,
            "protocol_error",
            ProtocolFailureClass::Infrastructure,
        ),
        (
            RendererErrorCode::ManifestInvalid,
            "manifest_invalid",
            ProtocolFailureClass::Infrastructure,
        ),
        (
            RendererErrorCode::ArtifactIoFailed,
            "artifact_io_failed",
            ProtocolFailureClass::Infrastructure,
        ),
        (
            RendererErrorCode::HashMismatch,
            "hash_mismatch",
            ProtocolFailureClass::Infrastructure,
        ),
        (
            RendererErrorCode::BuildFailed,
            "build_failed",
            ProtocolFailureClass::Task,
        ),
        (
            RendererErrorCode::ConfigInvalid,
            "config_invalid",
            ProtocolFailureClass::Task,
        ),
        (
            RendererErrorCode::ValidationFailed,
            "validation_failed",
            ProtocolFailureClass::Task,
        ),
        (
            RendererErrorCode::RendererStaleBuild,
            "renderer_stale_build",
            ProtocolFailureClass::Infrastructure,
        ),
    ];
    for (code, wire, class) in expected {
        assert_eq!(code.as_str(), wire);
        assert_eq!(code.classification(), class);
        assert_eq!(serde_json::to_value(code).unwrap(), wire);
        let error = RendererError::new(code, false, "Fixture error.");
        assert_eq!(error.classification, class);
        assert!(error.validate().is_ok());
        roundtrip(&error);
    }

    let mismatch = RendererError {
        code: RendererErrorCode::BuildFailed,
        classification: ProtocolFailureClass::Infrastructure,
        retryable: false,
        message: "Build failed.".to_owned(),
        details: serde_json::Map::new(),
    };
    assert!(
        mismatch
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/classification")
    );
    let converted = validate_renderer_error(&mismatch).unwrap_err();
    assert_eq!(converted.code, RendererErrorCode::ProtocolError);
    assert_eq!(
        converted.classification,
        ProtocolFailureClass::Infrastructure
    );
    assert!(
        validate_renderer_error(&RendererError::new(
            RendererErrorCode::BuildFailed,
            false,
            "Build failed."
        ))
        .is_ok()
    );

    let empty_message = RendererError::new(RendererErrorCode::Timeout, false, "   ");
    assert!(empty_message.validate().is_err());
    let long_message = RendererError::new(RendererErrorCode::Timeout, true, "x".repeat(2001));
    assert!(long_message.validate().is_err());
}

#[test]
fn ndjson_messages_parse_unknown_and_malformed() {
    let log = parse_ndjson_line(r#"{"type":"log","level":"warn","message":"warning"}"#)
        .unwrap()
        .unwrap();
    assert_eq!(
        log,
        AdapterMessage::Log {
            level: LogLevel::Warn,
            message: "warning".to_owned()
        }
    );
    assert!(!log.is_terminal());

    let progress = parse_ndjson_line(r#"{"type":"progress","phase":"render","percent":40}"#)
        .unwrap()
        .unwrap();
    assert_eq!(
        progress,
        AdapterMessage::Progress {
            phase: RenderPhase::Render,
            percent: 40.0
        }
    );

    let manifest_fixture = include_str!("fixtures/render_manifest.json").replace('\n', " ");
    let result_line = format!(
        r#"{{"type":"result","manifest":{}}}"#,
        manifest_fixture.trim()
    );
    let result = parse_ndjson_line(&result_line).unwrap().unwrap();
    assert!(result.is_terminal());
    match result {
        AdapterMessage::Result { manifest } => {
            assert_eq!(manifest, sample_manifest());
        }
        other => panic!("unexpected message: {other:?}"),
    }

    let error_line = r#"{"type":"error","error":{"code":"build_failed","classification":"task","retryable":false,"message":"Project build failed."}}"#;
    let error = parse_ndjson_line(error_line).unwrap().unwrap();
    assert!(error.is_terminal());
    match error {
        AdapterMessage::Error { error } => {
            assert_eq!(error.code, RendererErrorCode::BuildFailed);
            assert_eq!(error.classification, ProtocolFailureClass::Task);
            assert!(error.validate().is_ok());
        }
        other => panic!("unexpected message: {other:?}"),
    }

    assert_eq!(parse_ndjson_line("").unwrap(), None);
    assert_eq!(parse_ndjson_line("   ").unwrap(), None);
    assert_eq!(
        parse_ndjson_line(r#"{"type":"future_message","payload":{"x":1}}"#).unwrap(),
        None
    );
    assert_eq!(
        parse_ndjson_line(r#"{"type":"log","level":"info","message":"ok","extra":1}"#)
            .unwrap()
            .unwrap(),
        AdapterMessage::Log {
            level: LogLevel::Info,
            message: "ok".to_owned()
        }
    );

    let malformed = parse_ndjson_line("{not-json with TEST_secret_value_123}").unwrap_err();
    assert_eq!(malformed.code, RendererErrorCode::ProtocolError);
    assert_eq!(
        malformed.classification,
        ProtocolFailureClass::Infrastructure
    );
    assert!(!malformed.message.contains("TEST_secret_value_123"));
    assert!(!malformed.details.contains_key("line"));

    let wrong_shape = parse_ndjson_line(r#"{"type":"log","level":"info"}"#).unwrap_err();
    assert_eq!(wrong_shape.code, RendererErrorCode::ProtocolError);
}

#[test]
fn manifest_fixture_validation_and_roundtrip() {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/render_manifest.json")).unwrap();
    let request = sample_request();
    let manifest: RenderManifest = serde_json::from_value(fixture.clone()).unwrap();
    assert!(manifest.validate_against(&request).is_ok());
    assert_eq!(serde_json::to_value(&manifest).unwrap(), fixture);
    roundtrip(&manifest);
    roundtrip(&manifest.variants[0]);
    roundtrip(&manifest.artifacts[0]);
    roundtrip(&manifest.adapter);
}

#[test]
fn manifest_validation_rejects_identity_paths_caps_and_duplicates() {
    let request = sample_request();
    let base = sample_manifest();

    let mut wrong_id = base.clone();
    wrong_id.request_id = id(EVENT_ID);
    assert!(
        wrong_id
            .validate_against(&request)
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/request_id")
    );

    let mut wrong_adapter = base.clone();
    wrong_adapter.adapter.name = RendererAdapter::PlaywrightWeb;
    assert!(
        wrong_adapter
            .validate_against(&request)
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/adapter")
    );

    let mut wrong_commit = base.clone();
    wrong_commit.source_commit = "abcdef1".to_owned();
    assert!(
        wrong_commit
            .validate_against(&request)
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/source_commit")
    );

    let mut wrong_version = base.clone();
    wrong_version.manifest_version = 2;
    assert!(
        wrong_version
            .validate_against(&request)
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/manifest_version")
    );

    let mut wrong_variant_order = base.clone();
    wrong_variant_order.variants[0].id = "tablet".to_owned();
    assert!(
        wrong_variant_order
            .validate_against(&request)
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/variants/0/id")
    );

    let mut traversal = base.clone();
    traversal.variants[0].preview_path = "../escape/index.html".to_owned();
    let issues = traversal.validate_against(&request).unwrap_err();
    assert!(
        issues
            .iter()
            .any(|issue| issue.path == "/variants/0/preview_path")
    );

    for bad_path in [
        "/absolute/index.html",
        "C:/drive/index.html",
        "variants\\desktop\\index.html",
        "variants/../secret.png",
        "variants/desktop/index.html\0",
    ] {
        let mut bad = base.clone();
        bad.artifacts[0].path = bad_path.to_owned();
        let issues = bad.validate_against(&request).unwrap_err();
        assert!(
            issues.iter().any(|issue| issue.path == "/artifacts/0/path"),
            "path {bad_path} should be rejected"
        );
    }

    let mut duplicate = base.clone();
    duplicate.artifacts[1].path = duplicate.artifacts[0].path.clone();
    let issues = duplicate.validate_against(&request).unwrap_err();
    assert!(
        issues
            .iter()
            .any(|issue| issue.path == "/artifacts/1/path" && issue.code == "duplicate")
    );

    let mut undeclared = base.clone();
    undeclared.artifacts.pop();
    let issues = undeclared.validate_against(&request).unwrap_err();
    assert!(
        issues
            .iter()
            .any(|issue| issue.path == "/variants/0/artifact_paths")
    );

    let mut preview_missing = base.clone();
    preview_missing.variants[0]
        .artifact_paths
        .retain(|path| path != "variants/desktop/index.html");
    assert!(
        preview_missing
            .validate_against(&request)
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/variants/0/preview_path")
    );

    let mut screenshot_missing = base.clone();
    screenshot_missing.variants[0]
        .artifact_paths
        .retain(|path| path != "artifacts/desktop.png");
    assert!(
        screenshot_missing
            .validate_against(&request)
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/variants/0/screenshot_path")
    );

    let mut too_many = base.clone();
    too_many.artifacts.push(RenderArtifact {
        path: "artifacts/extra.png".to_owned(),
        kind: RenderArtifactKind::Screenshot,
        mime: "image/png".to_owned(),
        sha256: hash(HASH2),
        size_bytes: 1,
        variant_id: Some("desktop".to_owned()),
    });
    let mut small_counts = request.clone();
    small_counts.limits.max_artifacts = 2;
    let issues = too_many.validate_against(&small_counts).unwrap_err();
    assert!(
        issues
            .iter()
            .any(|issue| issue.path == "/artifacts" && issue.code == "too_many")
    );

    let mut oversized = base.clone();
    oversized.artifacts[1].size_bytes = request.limits.max_artifact_bytes + 1;
    assert!(
        oversized
            .validate_against(&request)
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/artifacts/1/size_bytes")
    );

    let mut total_too_big = base.clone();
    total_too_big.artifacts[0].size_bytes = request.limits.max_artifact_bytes;
    total_too_big.artifacts[1].size_bytes = request.limits.max_artifact_bytes;
    let mut small_total = request.clone();
    small_total.limits.max_total_artifact_bytes = request.limits.max_artifact_bytes;
    assert!(
        total_too_big
            .validate_against(&small_total)
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/artifacts")
    );

    let mut bad_variant_ref = base.clone();
    bad_variant_ref.artifacts[0].variant_id = Some("missing".to_owned());
    assert!(
        bad_variant_ref
            .validate_against(&request)
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/artifacts/0/variant_id")
    );

    let mut bad_mime = base.clone();
    bad_mime.artifacts[0].mime = "Text/HTML".to_owned();
    assert!(
        bad_mime
            .validate_against(&request)
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/artifacts/0/mime")
    );

    let mut bad_adapter_version = base;
    bad_adapter_version.adapter.protocol_version = 2;
    assert!(
        bad_adapter_version
            .validate_against(&request)
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/adapter")
    );
}

#[test]
fn renderer_registration_roundtrip() {
    let registration = RendererRegistration {
        name: RendererAdapter::PlaywrightWeb,
        adapter_version: "0.1.0".to_owned(),
        protocol_versions: vec![1],
    };
    roundtrip(&registration);
    assert_eq!(
        serde_json::to_value(&registration).unwrap(),
        json!({
            "name": "playwright-web",
            "adapter_version": "0.1.0",
            "protocol_versions": [1]
        })
    );
}
