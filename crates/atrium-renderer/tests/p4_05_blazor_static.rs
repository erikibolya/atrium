//! P4-05 blazor-static adapter protocol/config validation, toolchain resolution, real offline
//! .NET Razor/Blazor static render, Tailwind-from-source and renderer-lesson regression tests.
#![allow(clippy::all, clippy::pedantic)]

mod support;

use std::collections::BTreeMap;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use atrium_contracts::common::Metadata;
use atrium_contracts::domain::ProtocolFailureClass;
use atrium_contracts::renderer::{
    AdapterMessage, MIN_RENDER_ADDRESS_SPACE_BYTES, RenderAction, RenderArtifactKind,
    RendererAdapter, RendererErrorCode, RendererSandboxMode, parse_ndjson_line,
};
use atrium_contracts::validation::Validate as _;
use atrium_core::renderer::RendererLimitCaps;
use atrium_renderer::registry::{
    BLAZOR_STATIC_ADAPTER_VERSION, RendererRegistry, blazor_static_package,
};
use atrium_renderer::sandbox::SandboxConfig;
use atrium_renderer::{Orchestrator, OrchestratorConfig, OrchestratorError, RenderInvocation};
use serde_json::{Value, json};
use support::*;

fn blazor_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_atrium-renderer-blazor-static"))
}

fn blazor_registry() -> RendererRegistry {
    RendererRegistry::with_blazor_static(blazor_bin()).expect("blazor registry")
}

fn fixture_dir(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("adapters/blazor-static/fixtures")
        .join(name)
}

fn json_meta(value: Value) -> Metadata {
    value
        .as_object()
        .expect("object config")
        .iter()
        .map(|(key, item)| (key.clone(), item.clone()))
        .collect()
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

fn create_repo_from_dir(
    root: &Path,
    fixture: &Path,
    extra_files: &[(&str, &str)],
) -> (PathBuf, String) {
    let git = find_git();
    let repo = root.join("repo");
    fs::create_dir_all(&repo).unwrap();
    copy_dir_all(fixture, &repo);
    for (relative, content) in extra_files {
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
            "blazor fixture",
        ],
    );
    let commit = git_command(&git, &repo, &["rev-parse", "HEAD"]);
    (repo, commit)
}

fn run_adapter_direct(
    workspace: &Path,
    request: &atrium_contracts::renderer::RenderRequest,
    env_paths: &[PathBuf],
) -> (Vec<AdapterMessage>, String, i32) {
    let mut command = Command::new(blazor_bin());
    command
        .current_dir(workspace)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_clear();
    let separator = if cfg!(windows) { ";" } else { ":" };
    let path = env_paths
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(separator);
    command.env("PATH", path);
    if cfg!(windows) {
        for key in [
            "SystemRoot",
            "WINDIR",
            "ProgramW6432",
            "ProgramFiles",
            "ProgramData",
        ] {
            if let Ok(value) = std::env::var(key) {
                command.env(key, value);
            }
        }
    }
    let mut child = command.spawn().expect("spawn blazor adapter");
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

fn find_dotnet() -> Option<(PathBuf, String)> {
    let mut candidates = Vec::new();
    if let Ok(raw) = std::env::var("ATRIUM_RENDERER_DOTNET_BIN") {
        candidates.push(PathBuf::from(raw));
    }
    let names: &[&str] = if cfg!(windows) {
        &["dotnet.exe", "dotnet"]
    } else {
        &["dotnet"]
    };
    if let Some(raw) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&raw) {
            for name in names {
                candidates.push(dir.join(name));
            }
        }
    }
    if cfg!(windows) {
        candidates.push(PathBuf::from("C:/Program Files/dotnet/dotnet.exe"));
    } else {
        candidates.push(PathBuf::from("/usr/bin/dotnet"));
        candidates.push(PathBuf::from("/usr/share/dotnet/dotnet"));
    }
    for candidate in candidates {
        if !candidate.is_file() {
            continue;
        }
        let Ok(output) = Command::new(&candidate).arg("--version").output() else {
            continue;
        };
        if !output.status.success() {
            continue;
        }
        let version = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        if !version.is_empty() {
            return Some((candidate, version));
        }
    }
    None
}

fn find_node_24() -> Option<(PathBuf, String)> {
    let names: &[&str] = if cfg!(windows) {
        &["node.exe", "node"]
    } else {
        &["node"]
    };
    let mut candidates = Vec::new();
    if let Some(raw) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&raw) {
            for name in names {
                candidates.push(dir.join(name));
            }
        }
    }
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    candidates.push(repo.join(".tools/win-x64/node/node.exe"));
    candidates.push(repo.join(".tools/linux-x64/node/bin/node"));
    for candidate in candidates {
        if !candidate.is_file() {
            continue;
        }
        let Ok(output) = Command::new(&candidate).arg("--version").output() else {
            continue;
        };
        if !output.status.success() {
            continue;
        }
        let version = String::from_utf8_lossy(&output.stdout)
            .trim()
            .trim_start_matches('v')
            .to_owned();
        if version
            .split('.')
            .next()
            .and_then(|value| value.parse::<u32>().ok())
            == Some(24)
        {
            return Some((candidate, version));
        }
    }
    None
}

fn orchestrator(
    root: &Path,
    registry: RendererRegistry,
    toolchain_paths: Vec<PathBuf>,
) -> Orchestrator {
    let git = find_git();
    let render_root = root.join("render-workspaces");
    fs::create_dir_all(&render_root).unwrap();
    let mut config = OrchestratorConfig::new(render_root, git);
    config.sandbox = SandboxConfig {
        mode: RendererSandboxMode::Process,
        toolchain_paths,
        ..SandboxConfig::default()
    };
    config.sanitizer_policy = atrium_contracts::renderer::RendererSanitizerPolicy::default();
    config.limit_caps = RendererLimitCaps::default();
    Orchestrator::new(registry, config).expect("orchestrator")
}

fn razor_config() -> Value {
    json!({
        "project": "FixtureApp.csproj",
        "target_framework": "net10.0",
        "components": {
            "/": "FixtureApp.Pages.Home",
            "/about": "FixtureApp.Pages.About"
        },
        "tailwind": {
            "input": "Styles/app.css",
            "output": "styles/app.css",
            "generator": "script",
            "script": "tools/tailwind-build.mjs"
        }
    })
}

#[test]
fn blazor_static_registration_and_cli_version_are_honest() {
    let package = blazor_static_package();
    assert_eq!(package.name, RendererAdapter::BlazorStatic);
    assert_eq!(package.version, BLAZOR_STATIC_ADAPTER_VERSION);
    assert_eq!(package.protocol_version, 1);
    assert_eq!(package.executable, "atrium-renderer-blazor-static");
    assert!(package.validate().is_ok());
    let registry = blazor_registry();
    assert!(registry.contains(RendererAdapter::BlazorStatic));
    let selected = registry
        .select(RendererAdapter::BlazorStatic, 1, "^0.1.0")
        .unwrap();
    assert_eq!(selected.name, RendererAdapter::BlazorStatic);
    assert_eq!(selected.version, BLAZOR_STATIC_ADAPTER_VERSION);
    assert!(matches!(
        registry.select(RendererAdapter::BlazorStatic, 2, "*"),
        Err(atrium_core::renderer::AdapterSelectionError::UnsupportedProtocol { .. })
    ));
    let version = Command::new(blazor_bin())
        .arg("--version")
        .output()
        .expect("version");
    assert!(version.status.success());
    let text = String::from_utf8_lossy(&version.stdout);
    assert!(text.contains("atrium-renderer-blazor-static"));
    assert!(text.contains(BLAZOR_STATIC_ADAPTER_VERSION));
    assert!(text.contains("protocol 1"));
}

#[test]
fn blazor_static_protocol_config_and_toolchain_errors_are_typed() {
    let root = unique_temp("blazor-config");
    let workspace = root.join("work");
    fs::create_dir_all(workspace.join("source")).unwrap();
    copy_dir_all(&fixture_dir("razor-app"), &workspace.join("source"));
    fs::create_dir_all(workspace.join("out")).unwrap();
    fs::create_dir_all(workspace.join("tmp")).unwrap();
    fs::create_dir_all(workspace.join("home")).unwrap();
    fs::create_dir_all(workspace.join("cache")).unwrap();
    let empty = root.join("empty-path");
    fs::create_dir_all(&empty).unwrap();
    let env_paths = [empty.clone()];

    let valid = request(
        "9f2c1ab",
        RenderAction::Validate,
        RendererAdapter::BlazorStatic,
        json_meta(razor_config()),
    );

    let cases: Vec<(&str, Metadata, RendererErrorCode)> = vec![
        (
            "missing config",
            Metadata::new(),
            RendererErrorCode::ConfigInvalid,
        ),
        (
            "unknown field",
            json_meta(
                json!({"project": "FixtureApp.csproj", "components": {"/": "FixtureApp.Pages.Home"}, "unknown": true}),
            ),
            RendererErrorCode::ConfigInvalid,
        ),
        (
            "project traversal",
            json_meta(
                json!({"project": "../escape.csproj", "components": {"/": "FixtureApp.Pages.Home"}}),
            ),
            RendererErrorCode::ConfigInvalid,
        ),
        (
            "project not csproj",
            json_meta(
                json!({"project": "FixtureApp.txt", "components": {"/": "FixtureApp.Pages.Home"}}),
            ),
            RendererErrorCode::ConfigInvalid,
        ),
        (
            "no components",
            json_meta(json!({"project": "FixtureApp.csproj"})),
            RendererErrorCode::ConfigInvalid,
        ),
        (
            "invalid component type",
            json_meta(json!({"project": "FixtureApp.csproj", "components": {"/": "Bad Type!"}})),
            RendererErrorCode::ConfigInvalid,
        ),
        (
            "unmapped route",
            json_meta(
                json!({"project": "FixtureApp.csproj", "components": {"/": "FixtureApp.Pages.Home"}}),
            ),
            RendererErrorCode::ConfigInvalid,
        ),
        (
            "tailwind script generator without script",
            json_meta(json!({
                "project": "FixtureApp.csproj",
                "components": {"/": "FixtureApp.Pages.Home"},
                "tailwind": {"input": "Styles/app.css", "output": "styles/app.css", "generator": "script"}
            })),
            RendererErrorCode::ConfigInvalid,
        ),
        (
            "assets traversal",
            json_meta(
                json!({"project": "FixtureApp.csproj", "components": {"/": "FixtureApp.Pages.Home"}, "assets": "../wwwroot"}),
            ),
            RendererErrorCode::ConfigInvalid,
        ),
        (
            "missing project",
            json_meta(
                json!({"project": "Missing.csproj", "components": {"/": "FixtureApp.Pages.Home"}}),
            ),
            RendererErrorCode::ValidationFailed,
        ),
        (
            "tfm mismatch",
            json_meta(json!({
                "project": "FixtureApp.csproj",
                "target_framework": "net11.0",
                "components": {"/": "FixtureApp.Pages.Home"}
            })),
            RendererErrorCode::ValidationFailed,
        ),
        (
            "missing assets dir",
            json_meta(json!({
                "project": "FixtureApp.csproj",
                "components": {"/": "FixtureApp.Pages.Home"},
                "assets": "missing-assets"
            })),
            RendererErrorCode::ValidationFailed,
        ),
    ];
    for (label, adapter_config, expected_code) in cases {
        let mut req = valid.clone();
        req.adapter_config = adapter_config;
        if label == "unmapped route" {
            req.variants[0].route = Some("/about".to_owned());
        }
        let (messages, stderr, code) = run_adapter_direct(&workspace, &req, &env_paths);
        assert_eq!(code, 0, "{label}: stderr {stderr}");
        match messages.last() {
            Some(AdapterMessage::Error { error }) => {
                assert_eq!(error.code, expected_code, "{label}");
                assert_eq!(error.classification, ProtocolFailureClass::Task, "{label}");
            }
            other => panic!("{label}: expected typed error, got {other:?}"),
        }
    }

    // Low address space violates the .NET/GC sandbox lesson before any toolchain call.
    let mut low_address = valid.clone();
    low_address.adapter_config = json_meta(json!({
        "project": "FixtureApp.csproj",
        "components": {"/": "FixtureApp.Pages.Home"}
    }));
    low_address.limits.address_space_bytes = MIN_RENDER_ADDRESS_SPACE_BYTES / 4;
    let (messages, _stderr, code) = run_adapter_direct(&workspace, &low_address, &env_paths);
    assert_eq!(code, 0);
    match messages.last() {
        Some(AdapterMessage::Error { error }) => {
            assert_eq!(error.code, RendererErrorCode::ConfigInvalid);
            assert_eq!(error.classification, ProtocolFailureClass::Task);
            assert_eq!(
                error.details.get("reason"),
                Some(&json!("address_space_too_low"))
            );
        }
        other => panic!("expected address space error, got {other:?}"),
    }

    // Valid config with no dotnet in PATH -> toolchain_missing infrastructure error.
    let mut no_tailwind = valid.clone();
    no_tailwind.adapter_config = json_meta(json!({
        "project": "FixtureApp.csproj",
        "components": {"/": "FixtureApp.Pages.Home"}
    }));
    let (messages, _stderr, code) = run_adapter_direct(&workspace, &no_tailwind, &env_paths);
    assert_eq!(code, 0);
    match messages.last() {
        Some(AdapterMessage::Error { error }) => {
            assert_eq!(error.code, RendererErrorCode::ToolchainMissing);
            assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
            assert_eq!(error.details.get("reason"), Some(&json!("dotnet_missing")));
        }
        other => panic!("expected dotnet_missing, got {other:?}"),
    }

    // Protocol/version/routing errors and empty stdin exit 0 with typed protocol errors.
    let mut wrong_version = no_tailwind.clone();
    wrong_version.protocol_version = 2;
    let (messages, _stderr, code) = run_adapter_direct(&workspace, &wrong_version, &env_paths);
    assert_eq!(code, 0);
    match messages.last() {
        Some(AdapterMessage::Error { error }) => {
            assert_eq!(error.code, RendererErrorCode::ProtocolError);
            assert_eq!(
                error.details.get("reason"),
                Some(&json!("protocol_unsupported"))
            );
        }
        other => panic!("unexpected {other:?}"),
    }
    let mut wrong_adapter = no_tailwind;
    wrong_adapter.adapter = RendererAdapter::PlaywrightWeb;
    let (messages, _stderr, code) = run_adapter_direct(&workspace, &wrong_adapter, &env_paths);
    assert_eq!(code, 0);
    assert!(matches!(
        messages.last(),
        Some(AdapterMessage::Error { error }) if error.code == RendererErrorCode::ProtocolError
    ));
    let output = Command::new(blazor_bin())
        .current_dir(&workspace)
        .stdin(Stdio::null())
        .output()
        .expect("empty stdin");
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    let message = parse_ndjson_line(stdout.lines().last().unwrap())
        .unwrap()
        .unwrap();
    assert!(matches!(
        message,
        AdapterMessage::Error { error } if error.code == RendererErrorCode::ProtocolError
    ));
    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn blazor_static_renders_fixture_with_real_dotnet_offline_and_rebuilds_tailwind() {
    let Some((dotnet, dotnet_version)) = find_dotnet() else {
        eprintln!("SKIP: blazor-static real render skipped: .NET SDK is unavailable");
        return;
    };
    let Some((node, node_version)) = find_node_24() else {
        eprintln!(
            "SKIP: blazor-static real render skipped: Node 24 is unavailable for Tailwind source build"
        );
        return;
    };
    let root = unique_temp("blazor-render");
    let (repo, commit) = create_repo_from_dir(
        &root,
        &fixture_dir("razor-app"),
        &[
            (".env", "TEST_ENV_SECRET=TEST_BLAZOR_SECRET_SENTINEL\n"),
            (
                "keys/server.pem",
                "-----BEGIN PRIVATE KEY-----\nTEST_BLAZOR_KEY_SENTINEL\n-----END PRIVATE KEY-----\n",
            ),
        ],
    );
    let toolchain_dirs = vec![
        dotnet.parent().unwrap().to_path_buf(),
        node.parent().unwrap().to_path_buf(),
    ];
    let orchestrator = orchestrator(&root, blazor_registry(), toolchain_dirs);
    let mut render_request = request(
        &commit,
        RenderAction::Render,
        RendererAdapter::BlazorStatic,
        json_meta(razor_config()),
    );
    render_request.variants = vec![
        atrium_contracts::renderer::RenderVariantRequest {
            id: "desktop".to_owned(),
            name: "Desktop".to_owned(),
            viewport: atrium_contracts::renderer::Viewport {
                width: 1440,
                height: 900,
                device_scale_factor: 1.0,
            },
            route: Some("/".to_owned()),
            theme: Some("light".to_owned()),
        },
        atrium_contracts::renderer::RenderVariantRequest {
            id: "phone".to_owned(),
            name: "Phone".to_owned(),
            viewport: atrium_contracts::renderer::Viewport {
                width: 390,
                height: 844,
                device_scale_factor: 1.0,
            },
            route: Some("/".to_owned()),
            theme: Some("dark".to_owned()),
        },
        atrium_contracts::renderer::RenderVariantRequest {
            id: "about".to_owned(),
            name: "About".to_owned(),
            viewport: atrium_contracts::renderer::Viewport {
                width: 800,
                height: 600,
                device_scale_factor: 1.0,
            },
            route: Some("/about".to_owned()),
            theme: None,
        },
    ];

    let mut validate_request = render_request.clone();
    validate_request.action = RenderAction::Validate;
    let validate_outcome = orchestrator
        .run(RenderInvocation::new(validate_request, repo.clone()))
        .await
        .expect("blazor validate succeeds");
    assert!(validate_outcome.artifacts.is_empty());
    assert_eq!(validate_outcome.manifest.variants.len(), 3);
    assert_eq!(
        validate_outcome.manifest.variants[0].preview_path,
        "variants/desktop/index.html"
    );
    assert!(
        validate_outcome.manifest.variants[0]
            .screenshot_path
            .is_none()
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
    assert_eq!(
        validate_outcome.manifest.metadata["build"]["tailwind_from_source"],
        json!(true)
    );
    assert_eq!(
        validate_outcome.manifest.metadata["toolchain"]["dotnet_add_global_tools_to_path"],
        json!(false)
    );
    assert_eq!(
        validate_outcome.manifest.metadata["toolchain"]["dotnet"],
        json!(dotnet_version)
    );
    drop(validate_outcome);

    let outcome = orchestrator
        .run(RenderInvocation::new(render_request.clone(), repo.clone()))
        .await
        .expect("blazor render succeeds");
    assert_eq!(outcome.adapter, RendererAdapter::BlazorStatic);
    assert_eq!(outcome.adapter_version, BLAZOR_STATIC_ADAPTER_VERSION);
    assert_eq!(outcome.protocol_version, 1);
    assert_eq!(outcome.manifest.variants.len(), 3);
    for variant in &outcome.manifest.variants {
        assert_eq!(
            variant.preview_path,
            format!("variants/{}/index.html", variant.id)
        );
        assert!(variant.screenshot_path.is_none());
    }
    let artifacts_by_path: BTreeMap<String, PathBuf> = outcome
        .artifacts
        .iter()
        .map(|artifact| (artifact.artifact.path.clone(), artifact.file_path.clone()))
        .collect();
    for id in ["desktop", "phone", "about"] {
        for expected in [
            format!("variants/{id}/index.html"),
            format!("variants/{id}/styles/app.css"),
            format!("variants/{id}/styles/site.css"),
            format!("variants/{id}/assets/logo.svg"),
        ] {
            assert!(
                artifacts_by_path.contains_key(&expected),
                "missing {expected}"
            );
        }
        assert!(!artifacts_by_path.contains_key(&format!("variants/{id}/app.js")));
    }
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
        assert!(!artifact.artifact.path.ends_with(".js"));
    }

    let desktop_html =
        fs::read_to_string(&artifacts_by_path["variants/desktop/index.html"]).unwrap();
    assert!(desktop_html.contains("Hello Blazor Fixture"));
    assert!(
        desktop_html.contains("gc-work-ok-"),
        "GC/thread workload must succeed: {desktop_html}"
    );
    assert!(desktop_html.contains("data-atrium-blazor-preview"));
    assert!(desktop_html.contains("data-theme=\"light\""));
    assert!(desktop_html.contains("styles/app.css"));
    assert!(!desktop_html.contains("<script"));
    assert!(!desktop_html.contains("stale-only-marker"));
    let phone_html = fs::read_to_string(&artifacts_by_path["variants/phone/index.html"]).unwrap();
    assert!(phone_html.contains("data-theme=\"dark\""));
    let about_html = fs::read_to_string(&artifacts_by_path["variants/about/index.html"]).unwrap();
    assert!(about_html.contains("About Blazor Fixture"));

    let app_css =
        fs::read_to_string(&artifacts_by_path["variants/desktop/styles/app.css"]).unwrap();
    assert!(app_css.contains("#14b8a6"), "app.css: {app_css}");
    assert!(app_css.contains("#0f172a"), "app.css: {app_css}");
    assert!(
        app_css.contains("padding") && app_css.contains("1rem"),
        "app.css: {app_css}"
    );
    assert!(
        !app_css.contains("stale-only-marker"),
        "stale CSS leaked: {app_css}"
    );
    assert!(!app_css.contains("#ff0000"), "stale CSS leaked: {app_css}");
    let site_css =
        fs::read_to_string(&artifacts_by_path["variants/desktop/styles/site.css"]).unwrap();
    assert!(site_css.contains(".safe-only"));
    for forbidden in ["@import", "evil.example", "url(", "expression", "behavior"] {
        assert!(
            !site_css.to_ascii_lowercase().contains(forbidden),
            "site.css kept {forbidden}: {site_css}"
        );
    }
    let svg = fs::read_to_string(&artifacts_by_path["variants/desktop/assets/logo.svg"]).unwrap();
    assert!(svg.contains("<rect"));
    for forbidden in ["<script", "onload", "foreignobject", "evil.example"] {
        assert!(
            !svg.to_ascii_lowercase().contains(forbidden),
            "logo.svg kept {forbidden}: {svg}"
        );
    }

    assert!(
        outcome
            .manifest
            .warnings
            .iter()
            .any(|warning| warning.contains("scripts removed from static preview"))
    );
    assert!(
        outcome
            .manifest
            .warnings
            .iter()
            .any(|warning| warning.contains("stale committed Tailwind CSS was ignored"))
    );
    assert!(
        outcome
            .manifest
            .warnings
            .iter()
            .any(|warning| warning.contains("removed SVG <script> element"))
    );
    assert_eq!(
        outcome.manifest.metadata["build"]["tailwind_from_source"],
        json!(true)
    );
    assert_eq!(
        outcome.manifest.metadata["build"]["tailwind_generator"],
        json!("script")
    );
    assert_eq!(
        outcome.manifest.metadata["build"]["source_build"],
        json!(true)
    );
    assert_eq!(
        outcome.manifest.metadata["build"]["target_framework"],
        json!("net10.0")
    );
    assert_eq!(
        outcome.manifest.metadata["toolchain"]["dotnet_add_global_tools_to_path"],
        json!(false)
    );
    assert_eq!(
        outcome.manifest.metadata["toolchain"]["nuget_offline_restore"],
        json!(true)
    );
    assert_eq!(
        outcome.manifest.metadata["toolchain"]["isolated_cli_home"],
        json!(true)
    );
    assert!(
        outcome.manifest.metadata["toolchain"]["dotnet"]
            .as_str()
            .is_some_and(|value| !value.is_empty())
    );
    assert_eq!(
        outcome.manifest.metadata["toolchain"]["node"],
        json!(node_version)
    );
    assert_eq!(
        outcome.manifest.metadata["toolchain"]["sandbox"]["address_space_bytes_minimum"],
        json!(MIN_RENDER_ADDRESS_SPACE_BYTES)
    );
    assert!(outcome.manifest.metadata["toolchain"]["sandbox"]["rlimit_nproc_per_uid"].is_null());
    assert_eq!(
        outcome.manifest.metadata["adapter"]["name"],
        json!("blazor-static")
    );
    assert_eq!(
        outcome.manifest.metadata["adapter"]["static_render"],
        json!(true)
    );
    assert!(outcome.workspace.home_dir().join("dotnet").is_dir());
    let root_text = root.to_string_lossy().into_owned();
    let repo_text = repo.to_string_lossy().into_owned();
    let serialized = serde_json::to_string(&outcome.manifest).unwrap();
    for forbidden in [
        "TEST_BLAZOR_SECRET_SENTINEL",
        "TEST_BLAZOR_KEY_SENTINEL",
        "TEST_ENV_SECRET",
        root_text.as_str(),
        repo_text.as_str(),
    ] {
        assert!(
            !serialized.contains(forbidden),
            "manifest leaked {forbidden}"
        );
    }
    for artifact in &outcome.artifacts {
        let bytes = fs::read(&artifact.file_path).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains("TEST_BLAZOR_SECRET_SENTINEL"));
        assert!(!text.contains("TEST_BLAZOR_KEY_SENTINEL"));
    }
    drop(outcome);
    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn blazor_static_toolchain_mismatch_missing_node_and_tailwind_cli_are_typed() {
    let Some((dotnet, _version)) = find_dotnet() else {
        eprintln!("SKIP: blazor-static toolchain error tests skipped: .NET SDK is unavailable");
        return;
    };
    let root = unique_temp("blazor-toolchain-errors");
    let (repo, commit) = create_repo_from_dir(&root, &fixture_dir("razor-app"), &[]);
    let dotnet_dir = dotnet.parent().unwrap().to_path_buf();

    // sdk_major mismatch -> toolchain_mismatch infrastructure.
    let orchestrator_dotnet = orchestrator(&root, blazor_registry(), vec![dotnet_dir.clone()]);
    let mismatch_request = request(
        &commit,
        RenderAction::Validate,
        RendererAdapter::BlazorStatic,
        json_meta(json!({
            "project": "FixtureApp.csproj",
            "target_framework": "net10.0",
            "sdk_major": 99,
            "components": {"/": "FixtureApp.Pages.Home"}
        })),
    );
    let error = match orchestrator_dotnet
        .run(RenderInvocation::new(mismatch_request, repo.clone()))
        .await
    {
        Err(OrchestratorError::Renderer(error)) => error,
        other => panic!("expected toolchain_mismatch, got {other:?}"),
    };
    assert_eq!(error.code, RendererErrorCode::ToolchainMismatch);
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);

    // Tailwind script generator with dotnet but no node -> toolchain_missing node_missing.
    let root2 = unique_temp("blazor-no-node");
    let (repo2, commit2) = create_repo_from_dir(&root2, &fixture_dir("razor-app"), &[]);
    let orchestrator_no_node = orchestrator(&root2, blazor_registry(), vec![dotnet_dir.clone()]);
    let no_node_request = request(
        &commit2,
        RenderAction::Validate,
        RendererAdapter::BlazorStatic,
        json_meta(razor_config()),
    );
    let error = match orchestrator_no_node
        .run(RenderInvocation::new(no_node_request, repo2))
        .await
    {
        Err(OrchestratorError::Renderer(error)) => error,
        other => panic!("expected node_missing, got {other:?}"),
    };
    assert_eq!(error.code, RendererErrorCode::ToolchainMissing);
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    assert_eq!(error.details.get("reason"), Some(&json!("node_missing")));

    // Tailwind CLI generator with no tailwindcss binary -> toolchain_missing tailwind_cli_missing.
    let root3 = unique_temp("blazor-no-tailwind");
    let (repo3, commit3) = create_repo_from_dir(&root3, &fixture_dir("razor-app"), &[]);
    let orchestrator_no_tailwind = orchestrator(&root3, blazor_registry(), vec![dotnet_dir]);
    let no_tailwind_request = request(
        &commit3,
        RenderAction::Validate,
        RendererAdapter::BlazorStatic,
        json_meta(json!({
            "project": "FixtureApp.csproj",
            "target_framework": "net10.0",
            "components": {"/": "FixtureApp.Pages.Home"},
            "tailwind": {"input": "Styles/app.css", "output": "styles/app.css", "generator": "cli"}
        })),
    );
    let error = match orchestrator_no_tailwind
        .run(RenderInvocation::new(no_tailwind_request, repo3))
        .await
    {
        Err(OrchestratorError::Renderer(error)) => error,
        other => panic!("expected tailwind_cli_missing, got {other:?}"),
    };
    assert_eq!(error.code, RendererErrorCode::ToolchainMissing);
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    assert_eq!(
        error.details.get("reason"),
        Some(&json!("tailwind_cli_missing"))
    );
    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&root2);
    let _ = fs::remove_dir_all(&root3);
}

#[tokio::test]
async fn blazor_static_build_compile_failure_is_task_build_failed() {
    let Some((dotnet, _version)) = find_dotnet() else {
        eprintln!("SKIP: blazor-static build failure test skipped: .NET SDK is unavailable");
        return;
    };
    let root = unique_temp("blazor-broken");
    let (repo, commit) = create_repo_from_dir(&root, &fixture_dir("broken-app"), &[]);
    let orchestrator = orchestrator(
        &root,
        blazor_registry(),
        vec![dotnet.parent().unwrap().to_path_buf()],
    );
    let broken_request = request(
        &commit,
        RenderAction::Render,
        RendererAdapter::BlazorStatic,
        json_meta(json!({
            "project": "BrokenApp.csproj",
            "target_framework": "net10.0",
            "assets": null,
            "components": {"/": "BrokenApp.Pages.Broken"}
        })),
    );
    let error = match orchestrator
        .run(RenderInvocation::new(broken_request, repo))
        .await
    {
        Err(OrchestratorError::Renderer(error)) => error,
        other => panic!("expected build_failed, got {other:?}"),
    };
    assert_eq!(error.code, RendererErrorCode::BuildFailed);
    assert_eq!(error.classification, ProtocolFailureClass::Task);
    assert_eq!(error.details.get("stage"), Some(&json!("build")));
    let _ = fs::remove_dir_all(&root);
}
