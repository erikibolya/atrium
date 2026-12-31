//! P4-04 playwright-web adapter protocol, profile validation, real headless browser render,
//! Tailwind-from-source, offline/network blocking and error-classification tests.
#![allow(clippy::all, clippy::pedantic)]

mod support;

use std::collections::BTreeMap;
use std::fs;
use std::io::Write as _;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use atrium_contracts::common::Metadata;
use atrium_contracts::domain::ProtocolFailureClass;
use atrium_contracts::renderer::{
    AdapterMessage, RenderAction, RenderArtifactKind, RendererAdapter, RendererErrorCode,
    RendererSandboxMode, parse_ndjson_line,
};
use atrium_contracts::validation::Validate as _;
use atrium_core::renderer::RendererLimitCaps;
use atrium_renderer::registry::{
    PLAYWRIGHT_WEB_ADAPTER_VERSION, RendererRegistry, playwright_web_package,
};
use atrium_renderer::sandbox::SandboxConfig;
use atrium_renderer::{Orchestrator, OrchestratorConfig, OrchestratorError, RenderInvocation};
use serde_json::{Value, json};
use support::*;

fn playwright_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_atrium-renderer-playwright-web"))
}

fn playwright_registry() -> RendererRegistry {
    RendererRegistry::with_playwright_web(playwright_bin()).expect("playwright registry")
}

fn fixture_dir(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("adapters/playwright-web/fixtures")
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

fn write_tree(root: &Path, files: &[(&str, &str)]) {
    for (relative, content) in files {
        let path = root.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, content).unwrap();
    }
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
    write_tree(&repo, extra_files);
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
            "playwright fixture",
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
    let mut command = Command::new(playwright_bin());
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
    let mut child = command.spawn().expect("spawn playwright adapter");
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

fn empty_dir(root: &Path) -> PathBuf {
    let dir = root.join("empty-path");
    fs::create_dir_all(&dir).unwrap();
    dir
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
    if std::env::var_os("CI").is_none() {
        let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        candidates.push(repo.join(".tools/win-x64/node/node.exe"));
        candidates.push(repo.join(".tools/linux-x64/node/bin/node"));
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
    missing_tool("Node 24")
}

fn missing_tool<T>(name: &str) -> Option<T> {
    assert!(
        std::env::var_os("CI").is_none(),
        "playwright-web requires {name} in CI"
    );
    eprintln!("SKIP: playwright-web requires {name}");
    None
}

fn find_browser() -> Option<PathBuf> {
    if let Ok(raw) =
        std::env::var("ATRIUM_RENDERER_BROWSER_BIN").or_else(|_| std::env::var("CHROME_PATH"))
    {
        let path = PathBuf::from(raw);
        if path.is_file() && headless_browser_usable(&path) {
            return Some(path);
        }
        if std::env::var_os("CI").is_some() {
            return missing_tool("a usable configured Chrome/Chromium/Edge");
        }
    }
    let names: &[&str] = if cfg!(windows) {
        &["chrome.exe", "chromium.exe", "msedge.exe"]
    } else {
        &[
            "google-chrome",
            "google-chrome-stable",
            "chromium",
            "chromium-browser",
            "chrome",
            "headless_shell",
        ]
    };
    if let Some(raw) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&raw) {
            for name in names {
                let candidate = dir.join(name);
                if candidate.is_file() && headless_browser_usable(&candidate) {
                    return Some(candidate);
                }
            }
        }
    }
    let mut candidates = Vec::new();
    if cfg!(windows) {
        for root in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            if let Ok(base) = std::env::var(root) {
                let base = PathBuf::from(base);
                candidates.push(base.join("Google/Chrome/Application/chrome.exe"));
                candidates.push(base.join("Chromium/Application/chrome.exe"));
                candidates.push(base.join("Microsoft/Edge/Application/msedge.exe"));
            }
        }
    } else {
        for candidate in [
            "/usr/bin/google-chrome",
            "/usr/bin/google-chrome-stable",
            "/usr/bin/chromium",
            "/usr/bin/chromium-browser",
            "/usr/bin/microsoft-edge",
        ] {
            candidates.push(PathBuf::from(candidate));
        }
    }
    candidates
        .into_iter()
        .find(|candidate| candidate.is_file() && headless_browser_usable(candidate))
        .or_else(|| missing_tool("headless Chrome/Chromium/Edge"))
}

/// Probes whether the discovered browser can actually launch headless in this environment.
fn headless_browser_usable(browser: &Path) -> bool {
    let profile = std::env::temp_dir().join(format!(
        "atrium-browser-probe-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |value| value.as_nanos())
    ));
    if fs::create_dir_all(&profile).is_err() {
        return false;
    }
    let mut command = Command::new(browser);
    command
        .args([
            "--headless=new",
            "--no-sandbox",
            "--disable-gpu",
            "--disable-dev-shm-usage",
            "--no-first-run",
            "--disable-extensions",
            "--mute-audio",
            "--dump-dom",
            "about:blank",
        ])
        .arg(format!("--user-data-dir={}", profile.display()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let Ok(mut child) = command.spawn() else {
        let _ = fs::remove_dir_all(&profile);
        return false;
    };
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut usable = false;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                usable = status.success();
                break;
            }
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break;
            }
        }
    }
    let _ = fs::remove_dir_all(&profile);
    usable
}

// Chromium creates a SingletonSocket under the workspace's TMPDIR. Keep the
// entire path (including Chrome's random subdirectory) within Linux sun_path.
#[cfg(target_os = "linux")]
fn browser_temp() -> PathBuf {
    use std::os::unix::fs::DirBuilderExt as _;
    let mut builder = fs::DirBuilder::new();
    builder.mode(0o700);
    for n in 0..256 {
        let path = std::env::temp_dir().join(format!("pw{:x}-{n:x}", std::process::id()));
        match builder.create(&path) {
            Ok(()) => return fs::canonicalize(path).expect("canonical browser test root"),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => panic!("create browser test root: {error}"),
        }
    }
    panic!("no free browser test root");
}

#[cfg(not(target_os = "linux"))]
fn browser_temp() -> PathBuf {
    unique_temp("pw-render")
}

fn orchestrator(
    root: &Path,
    registry: RendererRegistry,
    toolchain_paths: Vec<PathBuf>,
) -> Orchestrator {
    let git = find_git();
    let render_root = root.join("w");
    fs::create_dir_all(&render_root).unwrap();
    let mut config = OrchestratorConfig::new(render_root, git);
    config.sandbox = SandboxConfig {
        mode: RendererSandboxMode::Process,
        toolchain_paths,
        network: atrium_contracts::renderer::RenderNetworkPolicy::IsolatedLoopback,
        ..SandboxConfig::default()
    };
    config.sanitizer_policy = atrium_contracts::renderer::RendererSanitizerPolicy::default();
    config.limit_caps = RendererLimitCaps::default();
    Orchestrator::new(registry, config).expect("orchestrator")
}

fn decode_png_with_node(node: &Path, png: &Path) -> (u32, u32, [u8; 4]) {
    let script = r#"
const fs = require('fs'); const zlib = require('zlib');
const file = process.argv[process.argv.length - 1];
const b = fs.readFileSync(file);
let p = 8; let w = 0; let h = 0; let ct = 0; let bd = 0; const idat = [];
while (p < b.length) {
  const len = b.readUInt32BE(p);
  const type = b.toString('ascii', p + 4, p + 8);
  const data = b.subarray(p + 8, p + 8 + len);
  if (type === 'IHDR') { w = data.readUInt32BE(0); h = data.readUInt32BE(4); bd = data[8]; ct = data[9]; }
  if (type === 'IDAT') idat.push(data);
  p += 12 + len;
}
if (bd !== 8 || (ct !== 2 && ct !== 6)) throw new Error('unsupported png');
const raw = zlib.inflateSync(Buffer.concat(idat));
const bpp = ct === 6 ? 4 : 3;
const stride = w * bpp;
let prev = Buffer.alloc(stride);
let off = 0;
let pixel = null;
for (let y = 0; y < h; y++) {
  const f = raw[off++];
  const line = raw.subarray(off, off + stride);
  off += stride;
  const cur = Buffer.alloc(stride);
  for (let i = 0; i < stride; i++) {
    const a = i >= bpp ? cur[i - bpp] : 0;
    const bb = prev[i];
    const c = i >= bpp ? prev[i - bpp] : 0;
    let v = line[i];
    if (f === 1) v = (v + a) & 255;
    else if (f === 2) v = (v + bb) & 255;
    else if (f === 3) v = (v + ((a + bb) >> 1)) & 255;
    else if (f === 4) {
      const pa = Math.abs(bb - c); const pb = Math.abs(a - c); const pc = Math.abs(a + bb - 2 * c);
      v = (v + (pa <= pb && pa <= pc ? a : pb <= pc ? bb : c)) & 255;
    }
    cur[i] = v;
  }
  prev = cur;
  if (y === 5) {
    const px = [...cur.subarray(5 * bpp, 5 * bpp + bpp)];
    while (px.length < 4) px.push(255);
    pixel = px;
  }
}
console.log(JSON.stringify({ width: w, height: h, pixel }));
"#;
    let output = Command::new(node)
        .arg("-e")
        .arg(script)
        .arg(png)
        .output()
        .expect("node png decode");
    assert!(
        output.status.success(),
        "png decode failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: Value = serde_json::from_slice(&output.stdout).expect("png decode json");
    let width = u32::try_from(value["width"].as_u64().unwrap()).unwrap();
    let height = u32::try_from(value["height"].as_u64().unwrap()).unwrap();
    let pixel = value["pixel"].as_array().unwrap();
    (
        width,
        height,
        [
            u8::try_from(pixel[0].as_u64().unwrap()).unwrap(),
            u8::try_from(pixel[1].as_u64().unwrap()).unwrap(),
            u8::try_from(pixel[2].as_u64().unwrap()).unwrap(),
            u8::try_from(pixel[3].as_u64().unwrap()).unwrap(),
        ],
    )
}

#[test]
fn playwright_web_registration_and_cli_version_are_honest() {
    let package = playwright_web_package();
    assert_eq!(package.name, RendererAdapter::PlaywrightWeb);
    assert_eq!(package.version, PLAYWRIGHT_WEB_ADAPTER_VERSION);
    assert_eq!(package.protocol_version, 1);
    assert_eq!(package.executable, "atrium-renderer-playwright-web");
    assert!(package.validate().is_ok());
    let registry = playwright_registry();
    assert!(registry.contains(RendererAdapter::PlaywrightWeb));
    let selected = registry
        .select(RendererAdapter::PlaywrightWeb, 1, "^0.1.0")
        .unwrap();
    assert_eq!(selected.name, RendererAdapter::PlaywrightWeb);
    assert_eq!(selected.version, PLAYWRIGHT_WEB_ADAPTER_VERSION);
    assert!(matches!(
        registry.select(RendererAdapter::PlaywrightWeb, 2, "*"),
        Err(atrium_core::renderer::AdapterSelectionError::UnsupportedProtocol { .. })
    ));
    let version = Command::new(playwright_bin())
        .arg("--version")
        .output()
        .expect("version");
    assert!(version.status.success());
    let text = String::from_utf8_lossy(&version.stdout);
    assert!(text.contains("atrium-renderer-playwright-web"));
    assert!(text.contains(PLAYWRIGHT_WEB_ADAPTER_VERSION));
    assert!(text.contains("protocol 1"));
}

#[test]
fn playwright_web_protocol_and_config_validation_are_typed() {
    let root = unique_temp("pw-config");
    let workspace = root.join("work");
    fs::create_dir_all(workspace.join("source/styles")).unwrap();
    fs::create_dir_all(workspace.join("out")).unwrap();
    fs::create_dir_all(workspace.join("tmp")).unwrap();
    fs::create_dir_all(workspace.join("home")).unwrap();
    fs::create_dir_all(workspace.join("cache")).unwrap();
    fs::create_dir_all(workspace.join("xdg")).unwrap();
    write_tree(
        &workspace.join("source"),
        &[
            ("index.html", "<!doctype html><html><body>ok</body></html>"),
            ("styles/site.css", "body { color: #123456; }\n"),
            ("src/app.css", "@import \"tailwindcss\";\n"),
        ],
    );
    let empty = empty_dir(&root);
    let env_paths = [empty.clone()];

    let valid = request(
        "9f2c1ab",
        RenderAction::Validate,
        RendererAdapter::PlaywrightWeb,
        json_meta(json!({"profile": "static"})),
    );

    let cases: Vec<(&str, Metadata, RendererErrorCode, ProtocolFailureClass)> = vec![
        (
            "missing config",
            Metadata::new(),
            RendererErrorCode::ConfigInvalid,
            ProtocolFailureClass::Task,
        ),
        (
            "unknown field",
            json_meta(json!({"profile": "static", "unknown": true})),
            RendererErrorCode::ConfigInvalid,
            ProtocolFailureClass::Task,
        ),
        (
            "unsupported profile",
            json_meta(json!({"profile": "vite-magic"})),
            RendererErrorCode::ConfigInvalid,
            ProtocolFailureClass::Task,
        ),
        (
            "traversal entry",
            json_meta(json!({"profile": "static", "entry": "../escape.html"})),
            RendererErrorCode::ConfigInvalid,
            ProtocolFailureClass::Task,
        ),
        (
            "static with tailwind",
            json_meta(json!({
                "profile": "static",
                "tailwind": {"input": "src/app.css", "output": "styles/app.css", "generator": "cli"}
            })),
            RendererErrorCode::ConfigInvalid,
            ProtocolFailureClass::Task,
        ),
        (
            "invalid base_path",
            json_meta(json!({"profile": "static", "base_path": "/bad//path"})),
            RendererErrorCode::ConfigInvalid,
            ProtocolFailureClass::Task,
        ),
        (
            "privileged port",
            json_meta(json!({"profile": "static", "port": 80})),
            RendererErrorCode::ConfigInvalid,
            ProtocolFailureClass::Task,
        ),
        (
            "node_build missing build",
            json_meta(json!({"profile": "node_build"})),
            RendererErrorCode::ConfigInvalid,
            ProtocolFailureClass::Task,
        ),
        (
            "missing entry",
            json_meta(json!({"profile": "static", "entry": "missing.html"})),
            RendererErrorCode::ValidationFailed,
            ProtocolFailureClass::Task,
        ),
        (
            "missing tailwind input",
            json_meta(json!({
                "profile": "tailwind_source",
                "tailwind": {"input": "src/missing.css", "output": "styles/app.css", "generator": "cli"}
            })),
            RendererErrorCode::ValidationFailed,
            ProtocolFailureClass::Task,
        ),
    ];
    for (label, adapter_config, expected_code, expected_class) in cases {
        let mut req = valid.clone();
        req.adapter_config = adapter_config;
        let (messages, stderr, code) = run_adapter_direct(&workspace, &req, &env_paths);
        assert_eq!(code, 0, "{label}: stderr {stderr}");
        match messages.last() {
            Some(AdapterMessage::Error { error }) => {
                assert_eq!(error.code, expected_code, "{label}");
                assert_eq!(error.classification, expected_class, "{label}");
            }
            other => panic!("{label}: expected typed error, got {other:?}"),
        }
    }

    // Valid static config without Node/browser in PATH -> typed toolchain_missing.
    let (messages, _stderr, code) = run_adapter_direct(&workspace, &valid, &env_paths);
    assert_eq!(code, 0);
    match messages.last() {
        Some(AdapterMessage::Error { error }) => {
            assert_eq!(error.code, RendererErrorCode::ToolchainMissing);
            assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
            assert_eq!(error.details.get("reason"), Some(&json!("node_missing")));
        }
        other => panic!("expected node_missing, got {other:?}"),
    }

    // Protocol version mismatch, wrong adapter and empty stdin are protocol errors with exit 0.
    let mut wrong_version = valid.clone();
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
    let mut wrong_adapter = valid.clone();
    wrong_adapter.adapter = RendererAdapter::StaticHtml;
    let (messages, _stderr, code) = run_adapter_direct(&workspace, &wrong_adapter, &env_paths);
    assert_eq!(code, 0);
    assert!(matches!(
        messages.last(),
        Some(AdapterMessage::Error { error }) if error.code == RendererErrorCode::ProtocolError
    ));
    let output = Command::new(playwright_bin())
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

#[test]
fn playwright_web_missing_toolchain_errors_are_honest() {
    let root = unique_temp("pw-toolchain");
    let workspace = root.join("work");
    fs::create_dir_all(workspace.join("source")).unwrap();
    fs::create_dir_all(workspace.join("out")).unwrap();
    fs::write(
        workspace.join("source/index.html"),
        "<html><body>ok</body></html>",
    )
    .unwrap();
    let req = request(
        "9f2c1ab",
        RenderAction::Validate,
        RendererAdapter::PlaywrightWeb,
        json_meta(json!({"profile": "static"})),
    );

    // No node -> node_missing.
    let empty = empty_dir(&root);
    let (messages, _stderr, code) = run_adapter_direct(&workspace, &req, &[empty]);
    assert_eq!(code, 0);
    match messages.last() {
        Some(AdapterMessage::Error { error }) => {
            assert_eq!(error.code, RendererErrorCode::ToolchainMissing);
            assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
            assert_eq!(error.details.get("reason"), Some(&json!("node_missing")));
        }
        other => panic!("unexpected {other:?}"),
    }
    // Node present but browser missing -> browser_missing.
    if let Some((node, _)) = find_node_24() {
        let node_dir = node.parent().unwrap().to_path_buf();
        let (messages, _stderr, code) = run_adapter_direct(&workspace, &req, &[node_dir]);
        assert_eq!(code, 0);
        match messages.last() {
            Some(AdapterMessage::Error { error }) => {
                assert_eq!(error.code, RendererErrorCode::ToolchainMissing);
                assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
                assert_eq!(error.details.get("reason"), Some(&json!("browser_missing")));
            }
            other => panic!("unexpected {other:?}"),
        }
    }
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn ci_cannot_silently_skip_real_render() {
    let root = unique_temp("missing-render-tools");
    let empty = empty_dir(&root);
    let assert_failure = |path: &Path, reason: &str| {
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "playwright_web_renders_static_fixture_offline_in_real_headless_chrome",
            ])
            .env("CI", "true")
            .env("PATH", path)
            .env("ATRIUM_RENDERER_BROWSER_BIN", empty.join("missing"))
            .output()
            .unwrap();
        let report = String::from_utf8_lossy(&output.stdout).into_owned()
            + &String::from_utf8_lossy(&output.stderr);
        assert!(
            !output.status.success() && report.contains(reason) && report.contains("in CI"),
            "{report}"
        );
    };
    assert_failure(&empty, "Node 24");
    if let Some((node, _)) = find_node_24() {
        assert_failure(node.parent().unwrap(), "Chrome");
    }
    let _ = fs::remove_dir_all(root);
}

#[tokio::test]
async fn playwright_web_renders_static_fixture_offline_in_real_headless_chrome() {
    let Some((node, node_version)) = find_node_24() else {
        return;
    };
    let Some(browser) = find_browser() else {
        return;
    };
    let root = browser_temp();
    let listener = TcpListener::bind("127.0.0.1:0").expect("host listener");
    listener.set_nonblocking(true).unwrap();
    let listener_port = listener.local_addr().unwrap().port();

    let fixture = fixture_dir("static-site");
    let repo = root.join("repo");
    fs::create_dir_all(&repo).unwrap();
    copy_dir_all(&fixture, &repo);
    let html_path = repo.join("index.html");
    let original = fs::read_to_string(&html_path).unwrap();
    let injected = original.replace(
        "</body>",
        &format!("<img src=\"http://127.0.0.1:{listener_port}/probe.png\" alt=\"probe\"></body>"),
    );
    fs::write(&html_path, injected).unwrap();
    let git = find_git();
    write_tree(
        &repo,
        &[
            (".env", "TEST_ENV_SECRET=TEST_PW_SECRET_SENTINEL\n"),
            (
                "keys/server.pem",
                "-----BEGIN PRIVATE KEY-----\nTEST_PW_KEY_SENTINEL\n-----END PRIVATE KEY-----\n",
            ),
        ],
    );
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
            "playwright static fixture",
        ],
    );
    let commit = git_command(&git, &repo, &["rev-parse", "HEAD"]);

    let toolchain_dirs = vec![
        node.parent().unwrap().to_path_buf(),
        browser.parent().unwrap().to_path_buf(),
    ];
    let orchestrator = orchestrator(&root, playwright_registry(), toolchain_dirs);

    let mut render_request = request(
        &commit,
        RenderAction::Render,
        RendererAdapter::PlaywrightWeb,
        json_meta(json!({"profile": "static", "pdf": true})),
    );
    render_request.variants = vec![
        atrium_contracts::renderer::RenderVariantRequest {
            id: "desktop".to_owned(),
            name: "Desktop".to_owned(),
            viewport: atrium_contracts::renderer::Viewport {
                width: 1200,
                height: 800,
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
                device_scale_factor: 2.0,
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

    // Validate writes nothing and reports the requested variants/toolchain.
    let mut validate_request = render_request.clone();
    validate_request.action = RenderAction::Validate;
    let validate_outcome = orchestrator
        .run(RenderInvocation::new(validate_request, repo.clone()))
        .await
        .expect("validate succeeds");
    assert!(validate_outcome.artifacts.is_empty());
    assert_eq!(validate_outcome.manifest.variants.len(), 3);
    assert_eq!(
        validate_outcome.manifest.variants[0].preview_path,
        "variants/desktop/index.html"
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
        validate_outcome.manifest.metadata["toolchain"]["node"],
        json!(node_version)
    );
    drop(validate_outcome);

    let outcome = orchestrator
        .run(RenderInvocation::new(render_request, repo.clone()))
        .await
        .expect("static render with the probed browser");
    assert_eq!(outcome.adapter, RendererAdapter::PlaywrightWeb);
    assert_eq!(outcome.adapter_version, PLAYWRIGHT_WEB_ADAPTER_VERSION);
    assert_eq!(outcome.protocol_version, 1);
    assert!(!outcome.security_boundary, "process mode is dev-only");
    assert_eq!(outcome.manifest.variants.len(), 3);
    let variant_ids: Vec<&str> = outcome
        .manifest
        .variants
        .iter()
        .map(|variant| variant.id.as_str())
        .collect();
    assert_eq!(variant_ids, vec!["desktop", "phone", "about"]);
    for (variant, expected_preview) in outcome.manifest.variants.iter().zip([
        "variants/desktop/index.html",
        "variants/phone/index.html",
        "variants/about/index.html",
    ]) {
        assert_eq!(variant.preview_path, expected_preview);
        assert_eq!(
            variant.screenshot_path.as_deref(),
            Some(format!("artifacts/{}.png", variant.id).as_str())
        );
        assert!(
            variant
                .screenshot_path
                .as_deref()
                .is_some_and(|path| variant.artifact_paths.contains(&path.to_owned()))
        );
        assert!(variant.artifact_paths.contains(&variant.preview_path));
    }

    let artifacts_by_path: BTreeMap<String, &atrium_renderer::CollectedArtifact> = outcome
        .artifacts
        .iter()
        .map(|artifact| (artifact.artifact.path.clone(), artifact))
        .collect();
    for id in ["desktop", "phone", "about"] {
        let png = artifacts_by_path
            .get(&format!("artifacts/{id}.png"))
            .unwrap_or_else(|| panic!("missing png for {id}"));
        assert_eq!(png.artifact.kind, RenderArtifactKind::Screenshot);
        assert_eq!(png.artifact.mime, "image/png");
        let pdf = artifacts_by_path
            .get(&format!("artifacts/{id}.pdf"))
            .unwrap_or_else(|| panic!("missing pdf for {id}"));
        assert_eq!(pdf.artifact.kind, RenderArtifactKind::Pdf);
        assert_eq!(pdf.artifact.mime, "application/pdf");
        let pdf_bytes = fs::read(&pdf.file_path).unwrap();
        assert!(pdf_bytes.starts_with(b"%PDF-"));
    }
    for artifact in &outcome.artifacts {
        let bytes = fs::read(&artifact.file_path).unwrap();
        assert_eq!(
            artifact.artifact.sha256.as_str(),
            atrium_core::renderer::sha256_wire(&bytes)
        );
        assert_eq!(artifact.artifact.size_bytes, bytes.len() as u64);
        assert!(!artifact.artifact.path.ends_with(".js"));
    }

    let desktop_png = artifacts_by_path["artifacts/desktop.png"].file_path.clone();
    let phone_png = artifacts_by_path["artifacts/phone.png"].file_path.clone();
    let about_png = artifacts_by_path["artifacts/about.png"].file_path.clone();
    let (width, height, pixel) = decode_png_with_node(&node, &desktop_png);
    assert_eq!((width, height), (1200, 800));
    assert_eq!(&pixel[..3], &[20, 184, 166]);
    let (width, height, pixel) = decode_png_with_node(&node, &phone_png);
    assert_eq!((width, height), (780, 1688));
    assert_eq!(&pixel[..3], &[255, 0, 170]);
    let (width, height, pixel) = decode_png_with_node(&node, &about_png);
    assert_eq!((width, height), (800, 600));
    assert_eq!(&pixel[..3], &[20, 184, 166]);

    let desktop_html =
        fs::read_to_string(&artifacts_by_path["variants/desktop/index.html"].file_path).unwrap();
    assert!(desktop_html.contains("Playwright fixture"));
    assert!(desktop_html.contains("data-hydrated=\"true\""));
    assert!(desktop_html.contains("data-theme=\"light\""));
    assert!(desktop_html.contains("styles/site.css"));
    let lower = desktop_html.to_ascii_lowercase();
    for forbidden in [
        "<script",
        "onclick",
        "javascript:",
        "evil.example",
        &format!("127.0.0.1:{listener_port}"),
    ] {
        assert!(
            !lower.contains(&forbidden.to_ascii_lowercase()),
            "forbidden `{forbidden}` in {desktop_html}"
        );
    }
    let phone_html =
        fs::read_to_string(&artifacts_by_path["variants/phone/index.html"].file_path).unwrap();
    assert!(phone_html.contains("data-theme=\"dark\""));
    let about_html =
        fs::read_to_string(&artifacts_by_path["variants/about/index.html"].file_path).unwrap();
    assert!(about_html.contains("About fixture"));
    assert!(
        outcome
            .manifest
            .warnings
            .iter()
            .any(|warning| warning.contains("blocked external network requests")),
        "warnings: {:?}",
        outcome.manifest.warnings
    );
    assert!(
        outcome
            .manifest
            .warnings
            .iter()
            .any(|warning| warning.contains("removed <script> element"))
    );

    // External probe listener was not reached (Fetch interception + host resolver rules).
    std::thread::sleep(std::time::Duration::from_millis(100));
    match listener.accept() {
        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
        other => panic!("external probe reached host listener: {other:?}"),
    }
    drop(listener);

    assert_eq!(
        outcome.manifest.metadata["build"]["tailwind_from_source"],
        json!(false)
    );
    assert_eq!(
        outcome.manifest.metadata["build"]["profile"],
        json!("static")
    );
    assert_eq!(outcome.manifest.metadata["build"]["pdf"], json!(true));
    assert_eq!(
        outcome.manifest.metadata["toolchain"]["node"],
        json!(node_version)
    );
    assert!(
        outcome.manifest.metadata["toolchain"]["browser_version"]
            .as_str()
            .is_some_and(|value| value.contains("Chrome"))
    );
    assert_eq!(
        outcome.manifest.metadata["adapter"]["name"],
        json!("playwright-web")
    );
    let root_text = root.to_string_lossy().into_owned();
    let repo_text = repo.to_string_lossy().into_owned();
    let serialized = serde_json::to_string(&outcome.manifest).unwrap();
    for forbidden in [
        "TEST_PW_SECRET_SENTINEL",
        "TEST_PW_KEY_SENTINEL",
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
        assert!(!text.contains("TEST_PW_SECRET_SENTINEL"));
        assert!(!text.contains("TEST_PW_KEY_SENTINEL"));
    }
    drop(outcome);
    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn playwright_web_rebuilds_tailwind_from_source_and_ignores_stale_css() {
    let Some((node, node_version)) = find_node_24() else {
        return;
    };
    let Some(browser) = find_browser() else {
        return;
    };
    let root = browser_temp();
    let (repo, commit) = create_repo_from_dir(&root, &fixture_dir("tailwind-source"), &[]);
    let toolchain_dirs = vec![
        node.parent().unwrap().to_path_buf(),
        browser.parent().unwrap().to_path_buf(),
    ];
    let orchestrator = orchestrator(&root, playwright_registry(), toolchain_dirs);
    let config = json!({
        "profile": "tailwind_source",
        "entry": "index.html",
        "tailwind": {
            "input": "src/app.css",
            "output": "styles/app.css",
            "generator": "script",
            "script": "tools/tailwind-build.mjs"
        }
    });
    let mut req = request(
        &commit,
        RenderAction::Render,
        RendererAdapter::PlaywrightWeb,
        json_meta(config),
    );
    req.variants[0].viewport.width = 800;
    req.variants[0].viewport.height = 600;
    req.variants[0].route = Some("/".to_owned());
    let outcome = orchestrator
        .run(RenderInvocation::new(req, repo.clone()))
        .await
        .expect("Tailwind render with the probed browser");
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
        outcome.manifest.metadata["toolchain"]["node"],
        json!(node_version)
    );
    let artifacts_by_path: BTreeMap<String, PathBuf> = outcome
        .artifacts
        .iter()
        .map(|artifact| (artifact.artifact.path.clone(), artifact.file_path.clone()))
        .collect();
    let css_path = artifacts_by_path
        .get("variants/desktop/styles/app.css")
        .expect("generated css artifact");
    let css = fs::read_to_string(css_path).unwrap();
    assert!(css.contains("#14b8a6"), "css: {css}");
    assert!(css.contains("background-color"), "css: {css}");
    assert!(
        css.contains("padding") && css.contains("1rem"),
        "css: {css}"
    );
    assert!(
        !css.contains("stale-only-marker"),
        "stale css leaked: {css}"
    );
    assert!(!css.contains("#ff0000"), "stale css leaked: {css}");
    let html = fs::read_to_string(
        artifacts_by_path
            .get("variants/desktop/index.html")
            .expect("html"),
    )
    .unwrap();
    assert!(html.contains("Tailwind source fixture"));
    assert!(html.contains("styles/app.css"));
    assert!(html.contains("new-source-class"));
    let png_path = artifacts_by_path
        .get("artifacts/desktop.png")
        .expect("screenshot");
    let (width, height, pixel) = decode_png_with_node(&node, png_path);
    assert_eq!((width, height), (800, 600));
    assert_eq!(
        &pixel[..3],
        &[20, 184, 166],
        "fresh Tailwind background must render"
    );
    drop(outcome);

    // Missing Tailwind CLI is an honest infrastructure toolchain_missing error.
    let cli_config = json!({
        "profile": "tailwind_source",
        "tailwind": {
            "input": "src/app.css",
            "output": "styles/app.css",
            "generator": "cli"
        }
    });
    let cli_request = request(
        &commit,
        RenderAction::Validate,
        RendererAdapter::PlaywrightWeb,
        json_meta(cli_config),
    );
    let error = match orchestrator
        .run(RenderInvocation::new(cli_request, repo))
        .await
    {
        Err(OrchestratorError::Renderer(error)) => error,
        other => panic!("expected toolchain_missing, got {other:?}"),
    };
    assert_eq!(error.code, RendererErrorCode::ToolchainMissing);
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    assert_eq!(
        error.details.get("reason"),
        Some(&json!("tailwind_cli_missing"))
    );
    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn playwright_web_build_failures_and_timeouts_are_classified() {
    let Some((node, _node_version)) = find_node_24() else {
        return;
    };
    let Some(browser) = find_browser() else {
        return;
    };
    let toolchain_dirs = vec![
        node.parent().unwrap().to_path_buf(),
        browser.parent().unwrap().to_path_buf(),
    ];

    let root = unique_temp("pw-build-error");
    let (repo, commit) = create_repo_from_dir(&root, &fixture_dir("broken-build"), &[]);
    let broken_orchestrator = orchestrator(&root, playwright_registry(), toolchain_dirs.clone());
    let request_broken = request(
        &commit,
        RenderAction::Render,
        RendererAdapter::PlaywrightWeb,
        json_meta(json!({
            "profile": "node_build",
            "build": {"script": "tools/build.mjs"}
        })),
    );
    let error = match broken_orchestrator
        .run(RenderInvocation::new(request_broken, repo.clone()))
        .await
    {
        Err(OrchestratorError::Renderer(error)) => error,
        other => panic!("expected build_failed, got {other:?}"),
    };
    assert_eq!(error.code, RendererErrorCode::BuildFailed);
    assert_eq!(error.classification, ProtocolFailureClass::Task);
    assert_eq!(error.details.get("stage"), Some(&json!("build")));
    let _ = fs::remove_dir_all(&root);

    let root = unique_temp("pw-build-timeout");
    let (repo, commit) = create_repo_from_dir(&root, &fixture_dir("hanging-build"), &[]);
    let timeout_orchestrator = orchestrator(&root, playwright_registry(), toolchain_dirs);
    let request_hanging = request(
        &commit,
        RenderAction::Render,
        RendererAdapter::PlaywrightWeb,
        json_meta(json!({
            "profile": "node_build",
            "build": {"script": "tools/build.mjs", "timeout_ms": 300}
        })),
    );
    let started = std::time::Instant::now();
    let error = match timeout_orchestrator
        .run(RenderInvocation::new(request_hanging, repo))
        .await
    {
        Err(OrchestratorError::Renderer(error)) => error,
        other => panic!("expected timeout, got {other:?}"),
    };
    assert_eq!(error.code, RendererErrorCode::Timeout);
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    assert!(started.elapsed() < std::time::Duration::from_secs(20));
    let _ = fs::remove_dir_all(&root);
}
