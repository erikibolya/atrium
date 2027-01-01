//! P4-03 static-html adapter protocol, render, sanitization and stale-CSS regression tests.
#![allow(clippy::all, clippy::pedantic)]

mod support;

use std::collections::BTreeMap;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use atrium_contracts::common::Metadata;
use atrium_contracts::renderer::{
    AdapterMessage, RenderAction, RenderArtifactKind, RenderRequest, RendererAdapter,
    RendererErrorCode, RendererSandboxMode, parse_ndjson_line,
};
use atrium_renderer::{OrchestratorError, RenderInvocation};
use serde_json::json;
use support::*;

fn static_html_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_atrium-renderer-static-html"))
}

fn static_config(entries: &[(&str, serde_json::Value)]) -> Metadata {
    metadata(entries)
}

fn write_tree(root: &Path, files: &[(&str, &str)]) {
    for (relative, content) in files {
        let path = root.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, content).unwrap();
    }
}

fn create_static_repo(root: &Path, files: &[(&str, &str)]) -> (PathBuf, String) {
    let git = find_git();
    let repo = root.join("repo");
    fs::create_dir_all(&repo).unwrap();
    for (relative, content) in files {
        let path = repo.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, content).unwrap();
    }
    git_command(&git, &repo, &["init", "-q"]);
    git_command(&git, &repo, &["add", "-A", "-f"]);
    git_command(
        &git,
        &repo,
        &[
            "-c",
            "user.name=Atrium Test",
            "-c",
            "user.email=atrium-test@example.invalid",
            "commit",
            "-q",
            "-m",
            "static fixture",
        ],
    );
    let commit = git_command(&git, &repo, &["rev-parse", "HEAD"]);
    (repo, commit)
}

fn run_adapter_direct(
    workspace: &Path,
    request: &RenderRequest,
) -> (Vec<AdapterMessage>, String, i32) {
    let mut child = Command::new(static_html_bin())
        .current_dir(workspace)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_clear()
        .env(
            "PATH",
            if cfg!(windows) {
                "C:\\Windows\\System32".to_owned()
            } else {
                "/usr/bin:/bin".to_owned()
            },
        )
        .spawn()
        .expect("spawn static-html");
    let mut stdin = child.stdin.take().unwrap();
    let line = serde_json::to_string(request).unwrap();
    stdin.write_all(line.as_bytes()).unwrap();
    stdin.write_all(b"\n").unwrap();
    drop(stdin);
    let output = child.wait_with_output().expect("adapter output");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut messages = Vec::new();
    for line in stdout.lines() {
        if let Some(message) = parse_ndjson_line(line).expect("valid adapter ndjson") {
            messages.push(message);
        }
    }
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    (messages, stderr, output.status.code().unwrap_or(-1))
}

#[tokio::test]
async fn static_html_validate_and_render_through_orchestrator_are_deterministic() {
    let root = unique_temp("static-orchestrator");
    let (repo, commit) = create_fixture_repo(&root);
    let git = find_git();
    let render_root = root.join("render-workspaces");
    fs::create_dir_all(&render_root).unwrap();
    let config = orchestrator_config(&render_root, &git, RendererSandboxMode::Process);
    let orchestrator =
        atrium_renderer::Orchestrator::new(static_html_registry(), config).expect("orchestrator");

    let validate_request = request(
        &commit,
        RenderAction::Validate,
        RendererAdapter::StaticHtml,
        static_config(&[("entry", json!("index.html")), ("styles", json!("built"))]),
    );
    let validate_outcome = orchestrator
        .run(RenderInvocation::new(validate_request, repo.clone()))
        .await
        .expect("validate succeeds");
    assert!(validate_outcome.artifacts.is_empty());
    assert_eq!(validate_outcome.manifest.variants.len(), 1);
    assert_eq!(
        validate_outcome.manifest.variants[0].preview_path,
        "variants/desktop/index.html"
    );
    assert!(
        validate_outcome.manifest.variants[0]
            .screenshot_path
            .is_none()
    );
    assert_eq!(
        validate_outcome.manifest.metadata["build"]["tailwind_from_source"],
        json!(false)
    );
    assert!(
        validate_outcome
            .workspace
            .output_dir()
            .read_dir()
            .unwrap()
            .next()
            .is_none()
    );

    let render_request = request(
        &commit,
        RenderAction::Render,
        RendererAdapter::StaticHtml,
        static_config(&[("entry", json!("index.html")), ("styles", json!("built"))]),
    );
    let outcome = orchestrator
        .run(RenderInvocation::new(render_request.clone(), repo.clone()))
        .await
        .expect("render succeeds");
    assert_eq!(outcome.adapter, RendererAdapter::StaticHtml);
    assert_eq!(outcome.adapter_version, env!("CARGO_PKG_VERSION"));
    assert_eq!(outcome.protocol_version, 1);
    assert_eq!(outcome.manifest.variants.len(), 1);
    let variant = &outcome.manifest.variants[0];
    assert_eq!(variant.preview_path, "variants/desktop/index.html");
    assert!(variant.screenshot_path.is_none());
    assert_eq!(variant.name, "Desktop 1440");
    let paths: Vec<String> = outcome
        .manifest
        .artifacts
        .iter()
        .map(|artifact| artifact.path.clone())
        .collect();
    assert_eq!(
        paths,
        vec![
            "variants/desktop/assets/logo.svg".to_owned(),
            "variants/desktop/index.html".to_owned(),
            "variants/desktop/styles/site.css".to_owned(),
        ]
    );
    assert!(
        outcome
            .manifest
            .artifacts
            .iter()
            .all(|artifact| artifact.variant_id.as_deref() == Some("desktop"))
    );
    assert_eq!(outcome.manifest.metadata["build"]["styles"], json!("built"));
    assert_eq!(
        outcome.manifest.metadata["build"]["tailwind_from_source"],
        json!(false)
    );
    let html = fs::read_to_string(
        outcome
            .artifacts
            .iter()
            .find(|artifact| artifact.artifact.path.ends_with("index.html"))
            .unwrap()
            .file_path
            .as_path(),
    )
    .unwrap();
    assert!(html.contains("Fixture"));
    assert!(html.contains("assets/logo.svg"));
    assert!(!html.contains(".env"));
    for artifact in &outcome.artifacts {
        let bytes = fs::read(&artifact.file_path).unwrap();
        assert_eq!(
            artifact.artifact.sha256.as_str(),
            atrium_core::renderer::sha256_wire(&bytes)
        );
        assert_eq!(artifact.artifact.size_bytes, bytes.len() as u64);
        assert_eq!(
            artifact.artifact.kind,
            match artifact.artifact.mime.as_str() {
                "text/html" => RenderArtifactKind::PreviewHtml,
                "text/css" => RenderArtifactKind::Css,
                _ => RenderArtifactKind::Asset,
            }
        );
    }
    let first_hashes: BTreeMap<String, String> = outcome
        .manifest
        .artifacts
        .iter()
        .map(|artifact| (artifact.path.clone(), artifact.sha256.to_string()))
        .collect();
    drop(outcome);

    let outcome2 = orchestrator
        .run(RenderInvocation::new(render_request, repo))
        .await
        .expect("second render succeeds");
    let second_hashes: BTreeMap<String, String> = outcome2
        .manifest
        .artifacts
        .iter()
        .map(|artifact| (artifact.path.clone(), artifact.sha256.to_string()))
        .collect();
    assert_eq!(first_hashes, second_hashes);
    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn static_html_sanitizes_malicious_fixture_and_never_copies_scripts() {
    let root = unique_temp("static-malicious");
    let files = [
        (
            "index.html",
            r##"<!doctype html><html><head><link rel="stylesheet" href="styles/bad.css"></head><body>
<h1 onclick="alert(1)">Hello</h1>
<script src="app.js"></script><script>alert('inline')</script>
<img src="https://evil.example/x.png" onerror="alert(2)" alt="x">
<a href="javascript:alert(3)">link</a>
<iframe src="https://evil.example"></iframe>
<form action="https://evil.example"><input name="q"></form>
<svg viewBox="0 0 10 10"><script>alert(4)</script><foreignObject><iframe src="https://evil.example"></iframe></foreignObject><rect width="10" height="10" fill="url(https://evil.example/x)"/></svg>
</body></html>"##,
        ),
        (
            "styles/bad.css",
            "@import url(\"https://evil.example/x.css\");\nbody { color: red; background: url(https://evil.example/bg.png); width: expression(alert(1)); behavior: url(x.htc); }\n",
        ),
        (
            "assets/logo.svg",
            "<svg xmlns=\"http://www.w3.org/2000/svg\" onload=\"alert(1)\"><script>alert(2)</script><foreignObject><iframe src=\"https://evil.example\"></iframe></foreignObject><rect width=\"4\" height=\"4\" fill=\"#14B8A6\"/></svg>",
        ),
        ("app.js", "alert('should not be emitted');"),
    ];
    let (repo, commit) = create_static_repo(&root, &files);
    let git = find_git();
    let render_root = root.join("render-workspaces");
    fs::create_dir_all(&render_root).unwrap();
    let config = orchestrator_config(&render_root, &git, RendererSandboxMode::Process);
    let orchestrator =
        atrium_renderer::Orchestrator::new(static_html_registry(), config).expect("orchestrator");
    let render_request = request(
        &commit,
        RenderAction::Render,
        RendererAdapter::StaticHtml,
        static_config(&[("entry", json!("index.html")), ("styles", json!("built"))]),
    );
    let outcome = orchestrator
        .run(RenderInvocation::new(render_request, repo))
        .await
        .expect("render succeeds");
    let paths: Vec<&str> = outcome
        .manifest
        .artifacts
        .iter()
        .map(|artifact| artifact.path.as_str())
        .collect();
    assert!(!paths.iter().any(|path| path.ends_with(".js")));
    assert!(
        outcome
            .manifest
            .warnings
            .iter()
            .any(|warning| warning.contains("scripts removed"))
    );
    assert!(!outcome.manifest.warnings.is_empty());
    for artifact in &outcome.artifacts {
        let content = fs::read_to_string(&artifact.file_path).unwrap_or_default();
        let lower = content.to_ascii_lowercase();
        for forbidden in [
            "alert(",
            "onclick",
            "onerror",
            "javascript:",
            "data:text",
            "https://evil",
            "evil.example",
            "<iframe",
            "<form",
            "<input",
            "expression",
            "behavior",
            "@import",
            "url(",
            "<foreignobject",
            "onload",
            "<script",
        ] {
            assert!(
                !lower.contains(forbidden),
                "forbidden `{forbidden}` in {}: {content}",
                artifact.artifact.path
            );
        }
    }
    let html = fs::read_to_string(
        outcome
            .artifacts
            .iter()
            .find(|artifact| artifact.artifact.path.ends_with("index.html"))
            .unwrap()
            .file_path
            .as_path(),
    )
    .unwrap();
    assert!(html.contains("Hello"));
    assert!(!html.contains("<script"));
    let css = fs::read_to_string(
        outcome
            .artifacts
            .iter()
            .find(|artifact| artifact.artifact.path.ends_with("bad.css"))
            .unwrap()
            .file_path
            .as_path(),
    )
    .unwrap();
    assert!(css.contains("color: red"));
    assert!(!css.contains("url("));
    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn static_html_rejects_bad_config_missing_assets_and_source_built_tailwind() {
    let root = unique_temp("static-errors");
    let (repo, commit) = create_fixture_repo(&root);
    let git = find_git();
    let render_root = root.join("render-workspaces");
    fs::create_dir_all(&render_root).unwrap();
    let config = orchestrator_config(&render_root, &git, RendererSandboxMode::Process);
    let orchestrator =
        atrium_renderer::Orchestrator::new(static_html_registry(), config).expect("orchestrator");

    let bad_configs: &[(&str, Metadata, RendererErrorCode)] = &[
        (
            "styles",
            static_config_value(&[("styles", json!("tailwind"))]),
            RendererErrorCode::ConfigInvalid,
        ),
        (
            "styles source",
            static_config_value(&[("styles", json!("source"))]),
            RendererErrorCode::ConfigInvalid,
        ),
        (
            "tailwind_from_source",
            static_config_value(&[("tailwind_from_source", json!(true))]),
            RendererErrorCode::ConfigInvalid,
        ),
        (
            "unknown field",
            static_config_value(&[("unknown", json!(true))]),
            RendererErrorCode::ConfigInvalid,
        ),
        (
            "traversal entry",
            static_config_value(&[("entry", json!("../escape.html"))]),
            RendererErrorCode::ConfigInvalid,
        ),
        (
            "missing entry",
            static_config_value(&[("entry", json!("missing.html"))]),
            RendererErrorCode::ValidationFailed,
        ),
    ];
    for (label, adapter_config, expected) in bad_configs {
        let request = support::request(
            &commit,
            RenderAction::Validate,
            RendererAdapter::StaticHtml,
            adapter_config.clone(),
        );
        let error = match orchestrator
            .run(RenderInvocation::new(request, repo.clone()))
            .await
        {
            Err(OrchestratorError::Renderer(error)) => error,
            other => panic!("{label}: unexpected result {other:?}"),
        };
        assert_eq!(error.code, *expected, "{label}");
        assert_eq!(
            error.classification,
            atrium_contracts::domain::ProtocolFailureClass::Task,
            "{label}"
        );
        if *label == "styles" {
            assert_eq!(
                error.details.get("reason"),
                Some(&json!("source_build_required"))
            );
            assert_eq!(
                error.details.get("suggested_adapters"),
                Some(&json!(["playwright-web", "blazor-static"]))
            );
        }
    }

    // Missing referenced local asset fails validation.
    let broken_root = unique_temp("static-missing-asset");
    let (broken_repo, broken_commit) = create_static_repo(
        &broken_root,
        &[(
            "index.html",
            "<!doctype html><html><head><link rel=\"stylesheet\" href=\"styles/missing.css\"></head><body>hi</body></html>",
        )],
    );
    let request = support::request(
        &broken_commit,
        RenderAction::Validate,
        RendererAdapter::StaticHtml,
        static_config(&[("entry", json!("index.html"))]),
    );
    // Use a fresh orchestrator whose git/workspace root is shared; repo path comes from invocation.
    let error = match orchestrator
        .run(RenderInvocation::new(request, broken_repo))
        .await
    {
        Err(OrchestratorError::Renderer(error)) => error,
        other => panic!("missing asset unexpected result: {other:?}"),
    };
    assert_eq!(error.code, RendererErrorCode::ValidationFailed);
    assert_eq!(
        error.details.get("missing_assets"),
        Some(&json!(["styles/missing.css"]))
    );

    // Stale committed CSS fixture: static-html treats CSS as prebuilt input and never claims
    // Tailwind-from-source; a source-build config is rejected instead of copying stale CSS.
    let stale_root = unique_temp("static-stale-css");
    let (stale_repo, stale_commit) = create_static_repo(
        &stale_root,
        &[
            (
                "index.html",
                "<!doctype html><html><head><link rel=\"stylesheet\" href=\"styles/compiled.css\"></head><body class=\"new-class\">hello</body></html>",
            ),
            ("styles/compiled.css", ".stale-only { color: red; }\n"),
            ("tailwind.config.js", "module.exports = {};\n"),
            ("styles/input.css", "@import \"tailwindcss\";\n"),
        ],
    );
    let request = support::request(
        &stale_commit,
        RenderAction::Render,
        RendererAdapter::StaticHtml,
        static_config(&[("styles", json!("built"))]),
    );
    let outcome = orchestrator
        .run(RenderInvocation::new(request, stale_repo.clone()))
        .await
        .expect("prebuilt static render");
    assert_eq!(
        outcome.manifest.metadata["build"]["tailwind_from_source"],
        json!(false)
    );
    assert!(
        outcome
            .manifest
            .warnings
            .iter()
            .any(|warning| warning.contains("scripts removed"))
    );
    let request = support::request(
        &stale_commit,
        RenderAction::Validate,
        RendererAdapter::StaticHtml,
        static_config(&[("styles", json!("tailwind"))]),
    );
    let error = match orchestrator
        .run(RenderInvocation::new(request, stale_repo))
        .await
    {
        Err(OrchestratorError::Renderer(error)) => error,
        other => panic!("unexpected result: {other:?}"),
    };
    assert_eq!(error.code, RendererErrorCode::ConfigInvalid);
    assert_eq!(
        error.details.get("reason"),
        Some(&json!("source_build_required"))
    );
    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&broken_root);
    let _ = fs::remove_dir_all(&stale_root);
}

fn static_config_value(entries: &[(&str, serde_json::Value)]) -> Metadata {
    metadata(entries)
}

#[test]
fn static_html_markdown_is_plain_text_without_reclassifying_unknown_binaries() {
    let root = unique_temp("static-markdown");
    let source = root.join("source");
    fs::create_dir_all(root.join("out")).unwrap();
    let markdown = "# Checkout\n\nPříliš žluťoučký kůň.\n";
    let names = ["README.md", "notes.markdown", "Guide.MD", "About.MarkDown"];
    write_tree(
        &source,
        &[("index.html", "<html><body>Checkout</body></html>")],
    );
    for name in names {
        fs::write(source.join(name), markdown).unwrap();
    }
    fs::write(source.join("unknown.bin"), [0xff, 0x00, 0x80]).unwrap();
    let request = request(
        "9f2c1ab",
        RenderAction::Render,
        RendererAdapter::StaticHtml,
        Metadata::new(),
    );
    let (messages, stderr, code) = run_adapter_direct(&root, &request);
    assert_eq!(code, 0, "{stderr}");
    let Some(AdapterMessage::Result { manifest }) = messages.last() else {
        panic!("expected render result: {:?}", messages.last());
    };
    manifest.validate_against(&request).unwrap();
    let artifact = |name: &str| {
        let path = format!("variants/desktop/{name}");
        manifest.artifacts.iter().find(|a| a.path == path).unwrap()
    };
    assert_eq!(artifact("unknown.bin").mime, "application/octet-stream");
    for name in names {
        let file = artifact(name);
        assert_eq!(file.kind, RenderArtifactKind::Asset);
        assert_eq!(file.mime, "text/plain", "{name}");
        assert_eq!(file.size_bytes, markdown.len() as u64);
        assert_eq!(
            file.sha256.as_str(),
            atrium_core::renderer::sha256_wire(markdown.as_bytes())
        );
        assert_eq!(
            fs::read(root.join("out").join(&file.path)).unwrap(),
            markdown.as_bytes()
        );
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn static_html_direct_protocol_conformance_and_error_messages() {
    let root = unique_temp("static-direct");
    let workspace = root.join("work");
    fs::create_dir_all(workspace.join("source/styles")).unwrap();
    fs::create_dir_all(workspace.join("out")).unwrap();
    write_tree(
        &workspace.join("source"),
        &[
            (
                "index.html",
                "<!doctype html><html><head><link rel=\"stylesheet\" href=\"styles/site.css\"></head><body><h1>Direct</h1><script>alert(1)</script></body></html>",
            ),
            ("styles/site.css", "body { color: #123456; }\n"),
        ],
    );
    let base = request(
        "9f2c1ab",
        RenderAction::Render,
        RendererAdapter::StaticHtml,
        static_config(&[("entry", json!("index.html")), ("styles", json!("built"))]),
    );

    let (messages, stderr, code) = run_adapter_direct(&workspace, &base);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        messages
            .iter()
            .any(|message| matches!(message, AdapterMessage::Progress { .. }))
    );
    let terminal = messages.last().expect("terminal message");
    let AdapterMessage::Result { manifest } = terminal else {
        panic!("expected result, got {terminal:?}");
    };
    assert_eq!(manifest.manifest_version, 1);
    assert_eq!(manifest.adapter.name, RendererAdapter::StaticHtml);
    assert_eq!(manifest.adapter.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(manifest.adapter.protocol_version, 1);
    assert_eq!(manifest.request_id, base.request_id);
    assert_eq!(manifest.source_commit, "9f2c1ab");
    assert!(manifest.validate_against(&base).is_ok());
    assert_eq!(manifest.artifacts.len(), 2);
    assert!(manifest.variants[0].screenshot_path.is_none());
    for artifact in &manifest.artifacts {
        let path = workspace.join("out").join(&artifact.path);
        let bytes = fs::read(&path).expect("artifact file");
        assert_eq!(
            artifact.sha256.as_str(),
            atrium_core::renderer::sha256_wire(&bytes)
        );
        assert_eq!(artifact.size_bytes, bytes.len() as u64);
        if artifact.path.ends_with(".html") {
            let html = String::from_utf8(bytes).unwrap();
            assert!(!html.contains("<script"));
            assert!(html.contains("Direct"));
        }
    }
    assert_eq!(
        manifest.metadata["build"]["tailwind_from_source"],
        json!(false)
    );
    let value = serde_json::to_value(manifest).unwrap();
    assert!(value["variants"][0].get("screenshot_path").is_none());
    let parsed: atrium_contracts::renderer::RenderManifest =
        serde_json::from_value(value).expect("roundtrip manifest");
    assert_eq!(&parsed, manifest);

    // Validate writes nothing.
    let validate_ws = root.join("validate-work");
    fs::create_dir_all(validate_ws.join("source")).unwrap();
    fs::create_dir_all(validate_ws.join("out")).unwrap();
    write_tree(
        &validate_ws.join("source"),
        &[("index.html", "<!doctype html><html><body>ok</body></html>")],
    );
    let validate_request = request(
        "9f2c1ab",
        RenderAction::Validate,
        RendererAdapter::StaticHtml,
        static_config(&[("entry", json!("index.html"))]),
    );
    let (messages, _stderr, code) = run_adapter_direct(&validate_ws, &validate_request);
    assert_eq!(code, 0);
    let AdapterMessage::Result { manifest } = messages.last().unwrap() else {
        panic!("expected validate result");
    };
    assert!(manifest.artifacts.is_empty());
    assert!(manifest.validate_against(&validate_request).is_ok());
    assert!(validate_ws.join("out").read_dir().unwrap().next().is_none());

    // Protocol version mismatch is typed with a machine reason and exit 0.
    let mut wrong_version = base.clone();
    wrong_version.protocol_version = 2;
    let (messages, _stderr, code) = run_adapter_direct(&workspace, &wrong_version);
    assert_eq!(code, 0);
    match messages.last().unwrap() {
        AdapterMessage::Error { error } => {
            assert_eq!(error.code, RendererErrorCode::ProtocolError);
            assert_eq!(
                error.classification,
                atrium_contracts::domain::ProtocolFailureClass::Infrastructure
            );
            assert_eq!(
                error.details.get("reason"),
                Some(&json!("protocol_unsupported"))
            );
        }
        other => panic!("unexpected terminal: {other:?}"),
    }

    // Strict config unknown field -> task config_invalid.
    let bad_config = request(
        "9f2c1ab",
        RenderAction::Render,
        RendererAdapter::StaticHtml,
        static_config(&[("unknown", json!(true))]),
    );
    let (messages, _stderr, code) = run_adapter_direct(&workspace, &bad_config);
    assert_eq!(code, 0);
    match messages.last().unwrap() {
        AdapterMessage::Error { error } => {
            assert_eq!(error.code, RendererErrorCode::ConfigInvalid);
            assert_eq!(
                error.classification,
                atrium_contracts::domain::ProtocolFailureClass::Task
            );
        }
        other => panic!("unexpected terminal: {other:?}"),
    }

    // Adapter mismatch and malformed NDJSON request.
    let mut wrong_adapter = base.clone();
    wrong_adapter.adapter = RendererAdapter::PlaywrightWeb;
    let (messages, _stderr, code) = run_adapter_direct(&workspace, &wrong_adapter);
    assert_eq!(code, 0);
    assert!(matches!(
        messages.last(),
        Some(AdapterMessage::Error { error }) if error.code == RendererErrorCode::ProtocolError
    ));

    let output = Command::new(static_html_bin())
        .current_dir(&workspace)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output();
    // No stdin content -> empty request line -> protocol_error, exit 0.
    let output = output.expect("run");
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = stdout.lines().last().unwrap();
    let message = parse_ndjson_line(line).unwrap().unwrap();
    assert!(matches!(
        message,
        AdapterMessage::Error { error } if error.code == RendererErrorCode::ProtocolError
    ));

    let version = Command::new(static_html_bin())
        .arg("--version")
        .output()
        .expect("version");
    assert!(version.status.success());
    let text = String::from_utf8_lossy(&version.stdout);
    assert!(text.contains("atrium-renderer-static-html"));
    assert!(text.contains(env!("CARGO_PKG_VERSION")));
    assert!(text.contains("protocol 1"));
    let _ = fs::remove_dir_all(&root);
}

fn copy_dir_all(source: &Path, destination: &Path) {
    fs::create_dir_all(destination).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let target = destination.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir_all(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn static_html_checked_in_fixture_site_is_sanitized_and_complete() {
    let root = unique_temp("static-fixture-site");
    let workspace = root.join("work");
    let fixture =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("adapters/static-html/fixtures/site");
    copy_dir_all(&fixture, &workspace.join("source"));
    fs::create_dir_all(workspace.join("out")).unwrap();
    let request = support::request(
        "fixture-commit",
        RenderAction::Render,
        RendererAdapter::StaticHtml,
        static_config(&[("entry", json!("index.html")), ("styles", json!("built"))]),
    );
    let (messages, stderr, code) = run_adapter_direct(&workspace, &request);
    assert_eq!(code, 0, "stderr: {stderr}");
    let AdapterMessage::Result { manifest } = messages.last().unwrap() else {
        panic!("expected fixture render result: {:?}", messages.last());
    };
    assert!(manifest.validate_against(&request).is_ok());
    let paths: Vec<&str> = manifest
        .artifacts
        .iter()
        .map(|artifact| artifact.path.as_str())
        .collect();
    assert!(paths.contains(&"variants/desktop/index.html"));
    assert!(paths.contains(&"variants/desktop/styles/site.css"));
    assert!(paths.contains(&"variants/desktop/assets/logo.svg"));
    assert!(!paths.iter().any(|path| path.ends_with(".js")));
    assert!(!manifest.warnings.is_empty());
    for artifact in &manifest.artifacts {
        let bytes = fs::read(workspace.join("out").join(&artifact.path)).unwrap();
        assert_eq!(
            artifact.sha256.as_str(),
            atrium_core::renderer::sha256_wire(&bytes)
        );
        assert_eq!(artifact.size_bytes, bytes.len() as u64);
        let text = String::from_utf8_lossy(&bytes).to_ascii_lowercase();
        for forbidden in [
            "<script",
            "onerror",
            "onload",
            "onclick",
            "javascript:",
            "https://",
            "evil.example",
            "<iframe",
            "<form",
            "@import",
            "url(https",
            "url(javascript",
            "expression",
            "behavior",
            "<foreignobject",
            "-moz-binding",
        ] {
            assert!(
                !text.contains(forbidden),
                "fixture artifact {} kept `{forbidden}`:\n{text}",
                artifact.path
            );
        }
    }
    let html = fs::read_to_string(workspace.join("out/variants/desktop/index.html")).unwrap();
    assert!(html.contains("Static fixture"));
    assert!(html.contains("styles/site.css"));
    assert!(html.contains("assets/logo.svg"));
    assert!(html.contains("docs/page.html"));
    assert_eq!(
        manifest.metadata["build"]["tailwind_from_source"],
        json!(false)
    );
    let _ = fs::remove_dir_all(&root);
}

#[cfg(unix)]
#[tokio::test]
async fn static_html_rejects_source_symlink_escape() {
    use std::os::unix::fs::symlink;

    let root = unique_temp("static-symlink");
    let workspace = root.join("work");
    fs::create_dir_all(workspace.join("source")).unwrap();
    fs::create_dir_all(workspace.join("out")).unwrap();
    fs::write(
        workspace.join("source/index.html"),
        "<html><body>ok</body></html>",
    )
    .unwrap();
    fs::write(root.join("outside.txt"), "outside secret").unwrap();
    symlink(root.join("outside.txt"), workspace.join("source/leak.txt")).unwrap();
    let request = support::request(
        "9f2c1ab",
        RenderAction::Render,
        RendererAdapter::StaticHtml,
        static_config(&[("entry", json!("index.html"))]),
    );
    let (messages, _stderr, code) = run_adapter_direct(&workspace, &request);
    assert_eq!(code, 0);
    match messages.last().unwrap() {
        AdapterMessage::Error { error } => {
            assert_eq!(error.code, RendererErrorCode::ValidationFailed);
            assert_eq!(
                error.classification,
                atrium_contracts::domain::ProtocolFailureClass::Task
            );
        }
        other => panic!("unexpected terminal: {other:?}"),
    }
    assert!(workspace.join("out").read_dir().unwrap().next().is_none());
    let _ = fs::remove_dir_all(&root);
}
