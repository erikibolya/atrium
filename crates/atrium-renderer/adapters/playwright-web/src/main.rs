//! First-party `playwright-web` renderer adapter executable implementing protocol v1 (P4-04).
//!
//! Reads one `RenderRequest` JSON line from stdin, validates strict project-profile configuration
//! (`static`, `tailwind_source`, `node_build`), resolves Node 24 and a Chrome/Chromium/Edge
//! binary from the sandbox environment/PATH, and runs an embedded dependency-free Node 24 driver
//! that builds from source, serves loopback, and captures headless browser screenshots/PDF/DOM
//! previews. This wrapper owns the NDJSON protocol, shared P4-02 sanitization, hash/size
//! verification, artifact caps, deterministic manifest assembly and typed error mapping.

#![forbid(unsafe_code)]
#![allow(clippy::too_many_lines)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, BufRead as _, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use atrium_contracts::common::Metadata;
use atrium_contracts::renderer::{
    AdapterDescriptor, AdapterMessage, LogLevel, MANIFEST_VERSION, RENDERER_PROTOCOL_VERSION,
    RenderAction, RenderArtifact, RenderArtifactKind, RenderManifest, RenderPhase, RenderRequest,
    RenderVariantManifest, RendererAdapter, RendererError, RendererErrorCode,
    RendererSanitizerPolicy, validate_renderer_error,
};
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::Validate as _;
use atrium_core::renderer::{
    ArtifactDigestExpectation, sha256_wire, validate_relative_posix_path, verify_artifact_bytes,
};
use atrium_renderer::protocol::supervisor_kill_process_tree;
use atrium_renderer::redact::DiagnosticsRedactor;
use atrium_renderer::registry::PLAYWRIGHT_WEB_ADAPTER_VERSION;
use atrium_renderer::sanitize::{sanitize_css, sanitize_html, sanitize_svg};
use serde::{Deserialize, Serialize};
use serde_json::json;

const MAX_REQUEST_LINE_BYTES: usize = 512 * 1024;
const MAX_DRIVER_STDOUT_BYTES: usize = 4 * 1024 * 1024;
const MAX_WARNINGS: usize = 100;
const MAX_WARNING_CHARS: usize = 500;
const DRIVER_SOURCE: &str = include_str!("../driver/render.mjs");
const NODE_MAJOR_REQUIRED: u32 = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum WebProfile {
    Static,
    TailwindSource,
    NodeBuild,
}

impl WebProfile {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Static => "static",
            Self::TailwindSource => "tailwind_source",
            Self::NodeBuild => "node_build",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum ScreenshotMode {
    #[default]
    Viewport,
    FullPage,
}

impl ScreenshotMode {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Viewport => "viewport",
            Self::FullPage => "full_page",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum TailwindGenerator {
    Script,
    Cli,
}

impl TailwindGenerator {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Script => "script",
            Self::Cli => "cli",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct BuildConfig {
    script: String,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TailwindConfig {
    input: String,
    output: String,
    #[serde(default)]
    script: Option<String>,
    #[serde(default)]
    generator: Option<TailwindGenerator>,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PlaywrightWebConfig {
    profile: WebProfile,
    #[serde(default = "default_entry")]
    entry: String,
    #[serde(default)]
    base_path: Option<String>,
    #[serde(default)]
    build: Option<BuildConfig>,
    #[serde(default)]
    tailwind: Option<TailwindConfig>,
    #[serde(default)]
    pdf: bool,
    #[serde(default)]
    screenshot_mode: ScreenshotMode,
    #[serde(default)]
    port: Option<u16>,
}

fn default_entry() -> String {
    "index.html".to_owned()
}

struct AdapterFailure {
    code: RendererErrorCode,
    message: String,
    details: serde_json::Map<String, serde_json::Value>,
}

impl AdapterFailure {
    fn new(code: RendererErrorCode, message: &str) -> Self {
        Self {
            code,
            message: message.to_owned(),
            details: serde_json::Map::new(),
        }
    }

    fn with_details(
        code: RendererErrorCode,
        message: &str,
        details: serde_json::Map<String, serde_json::Value>,
    ) -> Self {
        Self {
            code,
            message: message.to_owned(),
            details,
        }
    }

    fn into_error(self) -> RendererError {
        let mut error = RendererError::new(self.code, false, self.message);
        error.details = self.details;
        error
    }
}

struct ValidatedPlan {
    config: PlaywrightWebConfig,
    source_root: PathBuf,
    workspace_root: PathBuf,
}

struct ResolvedToolchain {
    node_path: PathBuf,
    node_version: String,
    browser_path: PathBuf,
    browser_name: &'static str,
    tailwind_cli: Option<PathBuf>,
}

#[derive(Debug, Deserialize)]
struct DriverResult {
    files: Vec<DriverFile>,
    variants: Vec<DriverVariant>,
    #[serde(default)]
    warnings: Vec<String>,
    toolchain: DriverToolchain,
}

#[derive(Debug, Deserialize)]
struct DriverFile {
    path: String,
    role: DriverRole,
    #[serde(default)]
    variant_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum DriverRole {
    PreviewHtml,
    Screenshot,
    Pdf,
    Css,
    Asset,
}

#[derive(Debug, Deserialize)]
struct DriverVariant {
    id: String,
    preview_path: String,
    #[serde(default)]
    screenshot_path: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DriverToolchain {
    #[serde(default)]
    browser_version: String,
}

enum DriverOutcome {
    Result(DriverResult),
    Error(RendererError),
}

fn emit(message: &AdapterMessage) {
    if let Ok(line) = serde_json::to_string(message) {
        let mut stdout = io::stdout().lock();
        let _ = writeln!(stdout, "{line}");
        let _ = stdout.flush();
    }
}

fn emit_progress(phase: RenderPhase, percent: f64) {
    emit(&AdapterMessage::Progress { phase, percent });
}

fn emit_log_redacted(level: LogLevel, message: &str, redactor: &DiagnosticsRedactor) {
    emit(&AdapterMessage::Log {
        level,
        message: redactor.redact(message, Some(MAX_WARNING_CHARS)),
    });
}

fn emit_failure(failure: AdapterFailure) -> ExitCode {
    emit(&AdapterMessage::Error {
        error: failure.into_error(),
    });
    ExitCode::SUCCESS
}

fn emit_result(manifest: RenderManifest) -> ExitCode {
    emit(&AdapterMessage::Result { manifest });
    ExitCode::SUCCESS
}

fn generated_at() -> Timestamp {
    Timestamp::now().unwrap_or_else(|_| {
        Timestamp::from_unix_millis(0)
            .unwrap_or_else(|_| unreachable!("epoch is a valid timestamp"))
    })
}

fn adapter_descriptor() -> AdapterDescriptor {
    AdapterDescriptor {
        name: RendererAdapter::PlaywrightWeb,
        version: PLAYWRIGHT_WEB_ADAPTER_VERSION.to_owned(),
        protocol_version: RENDERER_PROTOCOL_VERSION,
    }
}

fn read_request() -> Result<RenderRequest, AdapterFailure> {
    let mut stdin = io::stdin().lock();
    let mut bytes = Vec::new();
    stdin
        .by_ref()
        .take((MAX_REQUEST_LINE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| {
            AdapterFailure::new(
                RendererErrorCode::ProtocolError,
                "Failed to read the renderer request line.",
            )
        })?;
    if bytes.is_empty() {
        return Err(AdapterFailure::new(
            RendererErrorCode::ProtocolError,
            "Renderer request line is empty.",
        ));
    }
    if bytes.len() > MAX_REQUEST_LINE_BYTES {
        return Err(AdapterFailure::new(
            RendererErrorCode::ProtocolError,
            "Renderer request line exceeds the protocol cap.",
        ));
    }
    let line = std::str::from_utf8(&bytes).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ProtocolError,
            "Renderer request is not valid UTF-8.",
        )
    })?;
    let line = line.trim();
    if line.contains('\n') {
        return Err(AdapterFailure::new(
            RendererErrorCode::ProtocolError,
            "Exactly one renderer request JSON line is required.",
        ));
    }
    serde_json::from_str::<RenderRequest>(line).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ProtocolError,
            "Renderer request does not match protocol v1.",
        )
    })
}

fn validate_relative(path: &str, label: &str) -> Result<(), AdapterFailure> {
    validate_relative_posix_path(path, false).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ConfigInvalid,
            &format!("playwright-web config {label} must be a safe relative POSIX path."),
        )
    })
}

fn validate_base_path(base_path: &str) -> Result<(), AdapterFailure> {
    if !base_path.starts_with('/')
        || !base_path.ends_with('/')
        || base_path.contains("//")
        || base_path.contains("..")
        || base_path.contains('\\')
        || !base_path
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'.' | b'_' | b'-'))
    {
        return Err(AdapterFailure::new(
            RendererErrorCode::ConfigInvalid,
            "playwright-web config base_path must be an absolute safe path prefix ending with '/'.",
        ));
    }
    Ok(())
}

fn parse_config(request: &RenderRequest) -> Result<PlaywrightWebConfig, AdapterFailure> {
    let value = serde_json::Value::Object(request.adapter_config.clone());
    let config: PlaywrightWebConfig = serde_json::from_value(value).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ConfigInvalid,
            "playwright-web adapter_config is invalid or contains unknown fields.",
        )
    })?;
    validate_relative(&config.entry, "entry")?;
    if let Some(base_path) = config.base_path.as_deref() {
        validate_base_path(base_path)?;
    }
    if let Some(port) = config.port
        && port < 1024
    {
        return Err(AdapterFailure::new(
            RendererErrorCode::ConfigInvalid,
            "playwright-web config port must be 1024..=65535 when specified.",
        ));
    }
    if let Some(build) = &config.build {
        validate_relative(&build.script, "build.script")?;
        if build.args.len() > 16 {
            return Err(AdapterFailure::new(
                RendererErrorCode::ConfigInvalid,
                "playwright-web config build.args supports at most 16 arguments.",
            ));
        }
        for arg in &build.args {
            if arg.len() > 512 || arg.contains('\0') || arg.contains('\n') || arg.contains('\r') {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ConfigInvalid,
                    "playwright-web config build.args contains an invalid argument.",
                ));
            }
        }
        if let Some(timeout) = build.timeout_ms
            && !(100..=request.limits.wall_timeout_ms).contains(&timeout)
        {
            return Err(AdapterFailure::new(
                RendererErrorCode::ConfigInvalid,
                "playwright-web config build.timeout_ms is out of range.",
            ));
        }
    }
    if let Some(tailwind) = &config.tailwind {
        validate_relative(&tailwind.input, "tailwind.input")?;
        validate_relative(&tailwind.output, "tailwind.output")?;
        if let Some(script) = &tailwind.script {
            validate_relative(script, "tailwind.script")?;
        }
        let generator = tailwind.generator.unwrap_or(if tailwind.script.is_some() {
            TailwindGenerator::Script
        } else {
            TailwindGenerator::Cli
        });
        match generator {
            TailwindGenerator::Script if tailwind.script.is_none() => {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ConfigInvalid,
                    "playwright-web tailwind script generator requires tailwind.script.",
                ));
            }
            TailwindGenerator::Cli if tailwind.script.is_some() => {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ConfigInvalid,
                    "playwright-web tailwind cli generator must not define tailwind.script.",
                ));
            }
            _ => {}
        }
        if let Some(timeout) = tailwind.timeout_ms
            && !(100..=request.limits.wall_timeout_ms).contains(&timeout)
        {
            return Err(AdapterFailure::new(
                RendererErrorCode::ConfigInvalid,
                "playwright-web config tailwind.timeout_ms is out of range.",
            ));
        }
    }
    match config.profile {
        WebProfile::Static => {
            if config.build.is_some() || config.tailwind.is_some() {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ConfigInvalid,
                    "playwright-web static profile must not declare build or tailwind steps.",
                ));
            }
        }
        WebProfile::TailwindSource => {
            if config.build.is_some() || config.tailwind.is_none() {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ConfigInvalid,
                    "playwright-web tailwind_source profile requires tailwind config and no build config.",
                ));
            }
        }
        WebProfile::NodeBuild => {
            if config.build.is_none() {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ConfigInvalid,
                    "playwright-web node_build profile requires a build step.",
                ));
            }
        }
    }
    Ok(config)
}

fn resolve_contained_file(
    root: &Path,
    relative: &str,
    label: &str,
) -> Result<PathBuf, AdapterFailure> {
    validate_relative_posix_path(relative, false).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ConfigInvalid,
            &format!("{label} must be a safe relative POSIX path."),
        )
    })?;
    let mut current = root.to_path_buf();
    for segment in relative.split('/') {
        current.push(segment);
        let metadata = fs::symlink_metadata(&current).map_err(|_| {
            AdapterFailure::new(
                RendererErrorCode::ValidationFailed,
                &format!("{label} is missing from the source tree."),
            )
        })?;
        if metadata.file_type().is_symlink() {
            return Err(AdapterFailure::new(
                RendererErrorCode::ValidationFailed,
                "Source tree contains symlink entries.",
            ));
        }
    }
    let metadata = fs::symlink_metadata(&current).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ValidationFailed,
            &format!("{label} is missing from the source tree."),
        )
    })?;
    if !metadata.is_file() {
        return Err(AdapterFailure::new(
            RendererErrorCode::ValidationFailed,
            &format!("{label} is not a regular file."),
        ));
    }
    let canonical = fs::canonicalize(&current).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            &format!("{label} is unreadable."),
        )
    })?;
    if !canonical.starts_with(root) {
        return Err(AdapterFailure::new(
            RendererErrorCode::ValidationFailed,
            "Source path escapes the source tree.",
        ));
    }
    Ok(canonical)
}

fn validate_plan(
    request: &RenderRequest,
    config: PlaywrightWebConfig,
) -> Result<ValidatedPlan, AdapterFailure> {
    let current = std::env::current_dir().map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Working directory is unavailable.",
        )
    })?;
    let canonical_cwd = fs::canonicalize(&current).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Working directory is unavailable.",
        )
    })?;
    let snapshot_root = canonical_cwd.join("source");
    let canonical_snapshot = fs::canonicalize(&snapshot_root).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Source snapshot directory is unavailable.",
        )
    })?;
    if !canonical_snapshot.is_dir() || !canonical_snapshot.starts_with(&canonical_cwd) {
        return Err(AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Source snapshot directory is unavailable.",
        ));
    }
    let source_candidate = if request.project.source_dir == "." {
        canonical_snapshot.clone()
    } else {
        validate_relative_posix_path(&request.project.source_dir, true).map_err(|_| {
            AdapterFailure::new(
                RendererErrorCode::ConfigInvalid,
                "project.source_dir must be a safe relative POSIX path.",
            )
        })?;
        let mut path = canonical_snapshot.clone();
        for segment in request.project.source_dir.split('/') {
            if segment.is_empty() || segment == "." {
                continue;
            }
            path.push(segment);
            let meta = fs::symlink_metadata(&path).map_err(|_| {
                AdapterFailure::new(
                    RendererErrorCode::ValidationFailed,
                    "Declared source directory is missing from the snapshot.",
                )
            })?;
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ValidationFailed,
                    "Declared source directory is not a regular directory.",
                ));
            }
        }
        path
    };
    let canonical_source = fs::canonicalize(&source_candidate).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Source directory is unreadable.",
        )
    })?;
    if !canonical_source.is_dir() || !canonical_source.starts_with(&canonical_snapshot) {
        return Err(AdapterFailure::new(
            RendererErrorCode::ValidationFailed,
            "Declared source directory escapes the source snapshot.",
        ));
    }
    match config.profile {
        WebProfile::Static | WebProfile::TailwindSource => {
            resolve_contained_file(&canonical_source, &config.entry, "Config entry")?;
        }
        WebProfile::NodeBuild => {}
    }
    if let Some(tailwind) = &config.tailwind {
        resolve_contained_file(&canonical_source, &tailwind.input, "Tailwind input")?;
        if let Some(script) = &tailwind.script {
            resolve_contained_file(&canonical_source, script, "Tailwind build script")?;
        }
    }
    if let Some(build) = &config.build {
        resolve_contained_file(&canonical_source, &build.script, "Build script")?;
    }
    // Output directory must exist as a fresh regular directory under cwd.
    validate_relative_posix_path(&request.output_dir, false).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ConfigInvalid,
            "output_dir must be a safe relative POSIX path.",
        )
    })?;
    let output_candidate = canonical_cwd.join(&request.output_dir);
    let output_meta = fs::symlink_metadata(&output_candidate).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Output directory is missing.",
        )
    })?;
    if output_meta.file_type().is_symlink() || !output_meta.is_dir() {
        return Err(AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Output directory is not a regular directory.",
        ));
    }
    let canonical_output = fs::canonicalize(&output_candidate).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Output directory is unavailable.",
        )
    })?;
    if !canonical_output.starts_with(&canonical_cwd) {
        return Err(AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Output directory escapes the render workspace.",
        ));
    }
    Ok(ValidatedPlan {
        config,
        source_root: canonical_source,
        workspace_root: canonical_cwd,
    })
}

fn path_candidates(names: &[&str]) -> Option<PathBuf> {
    if let Some(raw) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&raw) {
            for name in names {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

fn env_file(vars: &[&str]) -> Option<PathBuf> {
    for name in vars {
        if let Some(raw) = std::env::var_os(name) {
            let trimmed = raw.to_string_lossy().trim().to_owned();
            if !trimmed.is_empty() {
                let path = PathBuf::from(trimmed);
                if path.is_file() {
                    return Some(path);
                }
            }
        }
    }
    None
}

fn run_version_command(program: &Path, arg: &str) -> Option<String> {
    let mut child = Command::new(program)
        .arg(arg)
        .env_clear()
        .envs(safe_child_env())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = supervisor_kill_process_tree(child.id(), true);
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(_) => return None,
        }
    }
    let mut stdout = String::new();
    if let Some(pipe) = child.stdout.take() {
        let _ = pipe.take(4096).read_to_string(&mut stdout);
    }
    let mut stderr = String::new();
    if let Some(pipe) = child.stderr.take() {
        let _ = pipe.take(4096).read_to_string(&mut stderr);
    }
    let status = child.wait().ok()?;
    if !status.success() {
        return None;
    }
    let text = stdout.trim();
    if text.is_empty() {
        None
    } else {
        Some(text.to_owned())
    }
}

fn safe_child_env() -> BTreeMap<String, String> {
    let mut env = BTreeMap::new();
    for key in [
        "PATH",
        "SystemRoot",
        "WINDIR",
        "HOME",
        "TMPDIR",
        "TMP",
        "TEMP",
    ] {
        if let Ok(value) = std::env::var(key) {
            env.insert(key.to_owned(), value);
        }
    }
    env
}

fn resolve_node() -> Result<(PathBuf, String), AdapterFailure> {
    let path = env_file(&["ATRIUM_RENDERER_NODE_BIN"]).or_else(|| {
        if cfg!(windows) {
            path_candidates(&["node.exe", "node"])
        } else {
            path_candidates(&["node"])
        }
    });
    let Some(path) = path else {
        return Err(AdapterFailure::with_details(
            RendererErrorCode::ToolchainMissing,
            "Node.js runtime was not found in the sandbox PATH.",
            serde_json::Map::from_iter([(
                "reason".to_owned(),
                serde_json::Value::String("node_missing".to_owned()),
            )]),
        ));
    };
    let Some(raw_version) = run_version_command(&path, "--version") else {
        return Err(AdapterFailure::with_details(
            RendererErrorCode::ToolchainMissing,
            "Node.js runtime version could not be determined.",
            serde_json::Map::from_iter([(
                "reason".to_owned(),
                serde_json::Value::String("node_version_failed".to_owned()),
            )]),
        ));
    };
    let version = raw_version.trim().trim_start_matches('v').to_owned();
    let major = version
        .split('.')
        .next()
        .and_then(|value| value.parse::<u32>().ok());
    if major != Some(NODE_MAJOR_REQUIRED) {
        return Err(AdapterFailure::with_details(
            RendererErrorCode::ToolchainMismatch,
            "playwright-web requires a Node.js 24 runtime.",
            serde_json::Map::from_iter([
                (
                    "requirement".to_owned(),
                    serde_json::Value::String("node 24".to_owned()),
                ),
                ("found".to_owned(), serde_json::Value::String(version)),
            ]),
        ));
    }
    Ok((path, version))
}

fn resolve_browser() -> Result<(PathBuf, &'static str), AdapterFailure> {
    if let Some(path) = env_file(&["ATRIUM_RENDERER_BROWSER_BIN", "CHROME_PATH", "EDGE_PATH"]) {
        let name = browser_name_for(&path);
        return Ok((path, name));
    }
    let names: &[&str] = if cfg!(windows) {
        &[
            "chrome.exe",
            "chromium.exe",
            "msedge.exe",
            "headless_shell.exe",
        ]
    } else {
        &[
            "google-chrome",
            "google-chrome-stable",
            "chromium",
            "chromium-browser",
            "chrome",
            "msedge",
            "headless_shell",
        ]
    };
    if let Some(path) = path_candidates(names) {
        let name = browser_name_for(&path);
        return Ok((path, name));
    }
    Err(AdapterFailure::with_details(
        RendererErrorCode::ToolchainMissing,
        "Headless Chrome, Chromium or Edge executable was not found in the sandbox PATH or browser environment.",
        serde_json::Map::from_iter([(
            "reason".to_owned(),
            serde_json::Value::String("browser_missing".to_owned()),
        )]),
    ))
}

fn browser_name_for(path: &Path) -> &'static str {
    let name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("browser")
        .to_ascii_lowercase();
    if name.contains("edge") {
        "msedge"
    } else if name.contains("chromium") {
        "chromium"
    } else if name.contains("headless") {
        "headless_shell"
    } else {
        "chrome"
    }
}

fn resolve_tailwind_cli(config: &PlaywrightWebConfig) -> Result<Option<PathBuf>, AdapterFailure> {
    let Some(tailwind) = &config.tailwind else {
        return Ok(None);
    };
    let generator = tailwind.generator.unwrap_or(if tailwind.script.is_some() {
        TailwindGenerator::Script
    } else {
        TailwindGenerator::Cli
    });
    if generator != TailwindGenerator::Cli {
        return Ok(None);
    }
    if let Some(path) = env_file(&["ATRIUM_RENDERER_TAILWIND_BIN"]) {
        return Ok(Some(path));
    }
    let path = if cfg!(windows) {
        path_candidates(&["tailwindcss.exe", "tailwindcss"])
    } else {
        path_candidates(&["tailwindcss"])
    };
    let Some(path) = path else {
        return Err(AdapterFailure::with_details(
            RendererErrorCode::ToolchainMissing,
            "Tailwind CSS CLI was not found in the sandbox PATH.",
            serde_json::Map::from_iter([(
                "reason".to_owned(),
                serde_json::Value::String("tailwind_cli_missing".to_owned()),
            )]),
        ));
    };
    Ok(Some(path))
}

fn resolve_toolchain(config: &PlaywrightWebConfig) -> Result<ResolvedToolchain, AdapterFailure> {
    let (node_path, node_version) = resolve_node()?;
    let tailwind_cli = resolve_tailwind_cli(config)?;
    let (browser_path, browser_name) = resolve_browser()?;
    Ok(ResolvedToolchain {
        node_path,
        node_version,
        browser_path,
        browser_name,
        tailwind_cli,
    })
}

fn workspace_redactor(plan: &ValidatedPlan) -> DiagnosticsRedactor {
    let mut paths = Vec::new();
    for path in [
        plan.workspace_root.clone(),
        plan.workspace_root.join("source"),
        plan.workspace_root.join("out"),
        plan.workspace_root.join("tmp"),
        plan.workspace_root.join("home"),
        plan.workspace_root.join("cache"),
        plan.source_root.clone(),
    ] {
        paths.push(path.to_string_lossy().into_owned());
    }
    DiagnosticsRedactor::new(Vec::new(), paths, 8192)
}

fn redact_error(mut error: RendererError, redactor: &DiagnosticsRedactor) -> RendererError {
    let message = redactor.redact(&error.message, Some(2000));
    error.message = if message.trim().is_empty() {
        "Renderer adapter reported an error.".to_owned()
    } else {
        message
    };
    if !error.details.is_empty() {
        let value = serde_json::Value::Object(error.details.clone());
        if let serde_json::Value::Object(map) = redactor.redact_json(&value) {
            error.details = map;
        } else {
            error.details.clear();
        }
    }
    error
}

fn write_driver_script(workspace_root: &Path) -> Result<PathBuf, AdapterFailure> {
    let tmp_dir = workspace_root.join("tmp");
    match fs::symlink_metadata(&tmp_dir) {
        Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {}
        Ok(_) => {
            return Err(AdapterFailure::new(
                RendererErrorCode::ArtifactIoFailed,
                "Workspace temp directory is unsafe.",
            ));
        }
        Err(_) => {
            fs::create_dir(&tmp_dir).map_err(|_| {
                AdapterFailure::new(
                    RendererErrorCode::ArtifactIoFailed,
                    "Workspace temp directory is unavailable.",
                )
            })?;
        }
    }
    let canonical_tmp = fs::canonicalize(&tmp_dir).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Workspace temp directory is unavailable.",
        )
    })?;
    if !canonical_tmp.starts_with(workspace_root) {
        return Err(AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Workspace temp directory escapes the render workspace.",
        ));
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let path = canonical_tmp.join(format!(
        "atrium-playwright-web-{}-{nanos}.mjs",
        std::process::id()
    ));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options.open(&path).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Failed to prepare adapter helper script.",
        )
    })?;
    file.write_all(DRIVER_SOURCE.as_bytes()).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Failed to prepare adapter helper script.",
        )
    })?;
    Ok(path)
}

#[derive(Serialize)]
struct DriverJob<'a> {
    request: &'a RenderRequest,
    config: &'a PlaywrightWebConfig,
    browser: String,
    browser_name: &'static str,
    node_version: String,
    tailwind_cli: Option<String>,
}

#[allow(clippy::too_many_lines)]
fn run_driver(
    request: &RenderRequest,
    plan: &ValidatedPlan,
    toolchain: &ResolvedToolchain,
    redactor: &DiagnosticsRedactor,
) -> Result<DriverOutcome, AdapterFailure> {
    let script_path = write_driver_script(&plan.workspace_root)?;
    let job = DriverJob {
        request,
        config: &plan.config,
        browser: toolchain.browser_path.to_string_lossy().into_owned(),
        browser_name: toolchain.browser_name,
        node_version: toolchain.node_version.clone(),
        tailwind_cli: toolchain
            .tailwind_cli
            .as_ref()
            .map(|path| path.to_string_lossy().into_owned()),
    };
    let job_line = serde_json::to_string(&job).map_err(|_| {
        let _ = fs::remove_file(&script_path);
        AdapterFailure::new(
            RendererErrorCode::ProtocolError,
            "Failed to encode the adapter job.",
        )
    })?;
    let spawn_result = Command::new(&toolchain.node_path)
        .arg(&script_path)
        .current_dir(&plan.workspace_root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn();
    let mut child: Child = if let Ok(child) = spawn_result {
        child
    } else {
        let _ = fs::remove_file(&script_path);
        return Err(AdapterFailure::with_details(
            RendererErrorCode::ToolchainMissing,
            "Node.js runtime could not be started.",
            serde_json::Map::from_iter([(
                "reason".to_owned(),
                serde_json::Value::String("node_spawn_failed".to_owned()),
            )]),
        ));
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(job_line.as_bytes());
        let _ = stdin.write_all(b"\n");
    }
    let stdout = child.stdout.take().ok_or_else(|| {
        AdapterFailure::new(
            RendererErrorCode::RendererCrash,
            "Adapter helper stdout pipe is unavailable.",
        )
    })?;
    let mut reader = io::BufReader::new(stdout);
    let mut total_bytes = 0usize;
    let mut terminal_error: Option<RendererError> = None;
    let mut driver_result: Option<DriverResult> = None;
    let mut internal_failure: Option<AdapterFailure> = None;
    let mut line = String::new();
    loop {
        line.clear();
        let read = reader.read_line(&mut line).map_err(|_| {
            AdapterFailure::new(
                RendererErrorCode::RendererCrash,
                "Failed to read adapter helper output.",
            )
        })?;
        if read == 0 {
            break;
        }
        total_bytes = total_bytes.saturating_add(read);
        if total_bytes > MAX_DRIVER_STDOUT_BYTES {
            internal_failure = Some(AdapterFailure::new(
                RendererErrorCode::OutputLimit,
                "Adapter helper output exceeded its internal byte cap.",
            ));
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let value: serde_json::Value = if let Ok(value) = serde_json::from_str(trimmed) {
            value
        } else {
            internal_failure = Some(AdapterFailure::new(
                RendererErrorCode::ProtocolError,
                "Adapter helper emitted malformed NDJSON.",
            ));
            break;
        };
        let message_type = value.get("type").and_then(serde_json::Value::as_str);
        if message_type == Some("driver_result") {
            if driver_result.is_some() || terminal_error.is_some() {
                internal_failure = Some(AdapterFailure::new(
                    RendererErrorCode::ProtocolError,
                    "Adapter helper emitted duplicate terminal output.",
                ));
                break;
            }
            let Some(result_value) = value.get("result") else {
                internal_failure = Some(AdapterFailure::new(
                    RendererErrorCode::ProtocolError,
                    "Adapter helper result is malformed.",
                ));
                break;
            };
            if let Ok(result) = serde_json::from_value::<DriverResult>(result_value.clone()) {
                driver_result = Some(result);
            } else {
                internal_failure = Some(AdapterFailure::new(
                    RendererErrorCode::ProtocolError,
                    "Adapter helper result is malformed.",
                ));
                break;
            }
            continue;
        }
        match serde_json::from_value::<AdapterMessage>(value.clone()) {
            Ok(AdapterMessage::Progress { phase, percent }) => {
                if !percent.is_finite() || !(0.0..=100.0).contains(&percent) {
                    internal_failure = Some(AdapterFailure::new(
                        RendererErrorCode::ProtocolError,
                        "Adapter helper emitted an invalid progress value.",
                    ));
                    break;
                }
                if driver_result.is_none() && terminal_error.is_none() {
                    emit(&AdapterMessage::Progress { phase, percent });
                }
            }
            Ok(AdapterMessage::Log { level, message }) => {
                if driver_result.is_none() && terminal_error.is_none() {
                    emit_log_redacted(level, &message, redactor);
                }
            }
            Ok(AdapterMessage::Error { error }) => {
                if terminal_error.is_some() || driver_result.is_some() {
                    internal_failure = Some(AdapterFailure::new(
                        RendererErrorCode::ProtocolError,
                        "Adapter helper emitted duplicate terminal output.",
                    ));
                    break;
                }
                if let Err(converted) = validate_renderer_error(&error) {
                    internal_failure = Some(AdapterFailure {
                        code: converted.code,
                        message: converted.message,
                        details: converted.details,
                    });
                    break;
                }
                terminal_error = Some(redact_error(error, redactor));
            }
            Ok(AdapterMessage::Result { .. } | AdapterMessage::Unknown) | Err(_) => {
                internal_failure = Some(AdapterFailure::new(
                    RendererErrorCode::ProtocolError,
                    "Adapter helper emitted an unsupported message.",
                ));
                break;
            }
        }
    }
    drop(reader);
    let status = wait_child(&mut child, Duration::from_secs(5));
    let _ = fs::remove_file(&script_path);
    if let Some(failure) = internal_failure {
        kill_child(&mut child);
        return Err(failure);
    }
    match (terminal_error, driver_result) {
        (Some(error), _) => Ok(DriverOutcome::Error(error)),
        (None, Some(result)) => {
            if !status.is_some_and(|status| status.success()) {
                return Err(AdapterFailure::new(
                    RendererErrorCode::RendererCrash,
                    "Adapter helper exited unexpectedly.",
                ));
            }
            Ok(DriverOutcome::Result(result))
        }
        (None, None) => {
            kill_child(&mut child);
            if status.is_some_and(|status| status.success()) {
                Err(AdapterFailure::new(
                    RendererErrorCode::ProtocolError,
                    "Adapter helper exited without a terminal result.",
                ))
            } else {
                Err(AdapterFailure::new(
                    RendererErrorCode::RendererCrash,
                    "Adapter helper crashed or exited non-zero.",
                ))
            }
        }
    }
}

fn wait_child(child: &mut Child, timeout: Duration) -> Option<std::process::ExitStatus> {
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) => {
                if Instant::now() >= deadline {
                    return None;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(_) => return None,
        }
    }
}

fn kill_child(child: &mut Child) {
    let _ = supervisor_kill_process_tree(child.id(), true);
    let _ = child.wait();
}

fn scan_out_tree(root: &Path) -> Result<BTreeMap<String, PathBuf>, AdapterFailure> {
    let mut files = BTreeMap::new();
    let mut stack = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, prefix)) = stack.pop() {
        let entries = fs::read_dir(&dir).map_err(|_| {
            AdapterFailure::new(
                RendererErrorCode::ArtifactIoFailed,
                "Output directory is unreadable.",
            )
        })?;
        for entry in entries {
            let entry = entry.map_err(|_| {
                AdapterFailure::new(
                    RendererErrorCode::ArtifactIoFailed,
                    "Output directory is unreadable.",
                )
            })?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ManifestInvalid,
                    "Output contains a non-UTF-8 file name.",
                ));
            };
            if name.is_empty() || name == "." || name == ".." {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ManifestInvalid,
                    "Output contains an unsafe file name.",
                ));
            }
            let rel = if prefix.is_empty() {
                name.to_owned()
            } else {
                format!("{prefix}/{name}")
            };
            if validate_relative_posix_path(&rel, false).is_err() {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ManifestInvalid,
                    "Output contains an unsafe relative path.",
                ));
            }
            let path = entry.path();
            let metadata = fs::symlink_metadata(&path).map_err(|_| {
                AdapterFailure::new(
                    RendererErrorCode::ArtifactIoFailed,
                    "Output entry is unreadable.",
                )
            })?;
            if metadata.file_type().is_symlink() {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ManifestInvalid,
                    "Output contains a symlink entry.",
                ));
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt as _;
                if metadata.is_file() && metadata.nlink() > 1 {
                    return Err(AdapterFailure::new(
                        RendererErrorCode::ManifestInvalid,
                        "Output contains a hardlink entry.",
                    ));
                }
            }
            if metadata.is_dir() {
                stack.push((path, rel));
            } else if metadata.is_file() {
                if files.insert(rel.clone(), path).is_some() {
                    return Err(AdapterFailure::new(
                        RendererErrorCode::ManifestInvalid,
                        "Output contains duplicate paths.",
                    ));
                }
            } else {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ManifestInvalid,
                    "Output contains a non-regular entry.",
                ));
            }
        }
    }
    Ok(files)
}

fn artifact_kind(
    role: DriverRole,
    path: &str,
) -> Result<(RenderArtifactKind, &'static str), AdapterFailure> {
    let extension = Path::new(path)
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase);
    let ext = extension.as_deref();
    let mapped = match role {
        DriverRole::PreviewHtml if matches!(ext, Some("html" | "htm")) => {
            (RenderArtifactKind::PreviewHtml, "text/html")
        }
        DriverRole::Screenshot if ext == Some("png") => {
            (RenderArtifactKind::Screenshot, "image/png")
        }
        DriverRole::Pdf if ext == Some("pdf") => (RenderArtifactKind::Pdf, "application/pdf"),
        DriverRole::Css if ext == Some("css") => (RenderArtifactKind::Css, "text/css"),
        DriverRole::Asset => match ext {
            Some("html" | "htm" | "css") => {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ManifestInvalid,
                    "Preview artifact role is inconsistent with its extension.",
                ));
            }
            Some("svg") => (RenderArtifactKind::Asset, "image/svg+xml"),
            Some("png") => (RenderArtifactKind::Asset, "image/png"),
            Some("jpg" | "jpeg") => (RenderArtifactKind::Asset, "image/jpeg"),
            Some("webp") => (RenderArtifactKind::Asset, "image/webp"),
            Some("gif") => (RenderArtifactKind::Asset, "image/gif"),
            Some("ico") => (RenderArtifactKind::Asset, "image/x-icon"),
            Some("json") => (RenderArtifactKind::Asset, "application/json"),
            Some("txt") => (RenderArtifactKind::Asset, "text/plain"),
            Some("xml") => (RenderArtifactKind::Asset, "application/xml"),
            Some("woff") => (RenderArtifactKind::Asset, "font/woff"),
            Some("woff2") => (RenderArtifactKind::Asset, "font/woff2"),
            Some("ttf") => (RenderArtifactKind::Asset, "font/ttf"),
            Some("otf") => (RenderArtifactKind::Asset, "font/otf"),
            _ => (RenderArtifactKind::Asset, "application/octet-stream"),
        },
        _ => {
            return Err(AdapterFailure::new(
                RendererErrorCode::ManifestInvalid,
                "Preview artifact role is inconsistent with its extension.",
            ));
        }
    };
    if matches!(ext, Some("js" | "mjs" | "cjs" | "ts")) {
        return Err(AdapterFailure::new(
            RendererErrorCode::ManifestInvalid,
            "Preview output contains unsupported script artifacts.",
        ));
    }
    Ok(mapped)
}

fn sanitize_artifact_bytes(
    relative: &str,
    bytes: Vec<u8>,
    policy: &RendererSanitizerPolicy,
    max_bytes: usize,
) -> Result<(Vec<u8>, Vec<String>), AdapterFailure> {
    let extension = Path::new(relative)
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase);
    let kind = match extension.as_deref() {
        Some("html" | "htm") => "html",
        Some("css") => "css",
        Some("svg") => "svg",
        _ => return Ok((bytes, Vec::new())),
    };
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > policy.max_input_bytes {
        return Err(AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Preview file exceeds the sanitizer input cap.",
        ));
    }
    let max_output = usize::try_from(policy.max_output_bytes)
        .unwrap_or(usize::MAX)
        .min(max_bytes);
    let text = String::from_utf8_lossy(&bytes);
    let outcome = match kind {
        "html" => sanitize_html(&text, max_output),
        "css" => sanitize_css(&text, max_output),
        _ => sanitize_svg(&text, max_output),
    }
    .map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Sanitized preview output exceeds the configured byte cap.",
        )
    })?;
    Ok((outcome.output.into_bytes(), outcome.warnings))
}

fn push_warning(warnings: &mut Vec<String>, warning: &str) {
    let bounded = warning.chars().take(MAX_WARNING_CHARS).collect::<String>();
    if warnings.len() < MAX_WARNINGS && !warnings.contains(&bounded) {
        warnings.push(bounded);
    }
}

fn validate_manifest(
    request: &RenderRequest,
    plan: &ValidatedPlan,
    toolchain: &ResolvedToolchain,
) -> RenderManifest {
    let entry = plan.config.entry.clone();
    let variants = request
        .variants
        .iter()
        .map(|variant| RenderVariantManifest {
            id: variant.id.clone(),
            name: variant.name.clone(),
            viewport: variant.viewport.clone(),
            route: variant.route.clone(),
            preview_path: format!("variants/{}/{}", variant.id, entry),
            screenshot_path: None,
            artifact_paths: vec![format!("variants/{}/{}", variant.id, entry)],
            warnings: Vec::new(),
        })
        .collect();
    let mut metadata = Metadata::new();
    metadata.insert(
        "build".to_owned(),
        json!({
            "profile": plan.config.profile.as_str(),
            "source_build": plan.config.profile != WebProfile::Static,
            "tailwind_from_source": plan.config.tailwind.is_some(),
            "entry": entry,
            "base_path": plan.config.base_path.as_deref().unwrap_or("/"),
            "screenshot_mode": plan.config.screenshot_mode.as_str(),
            "pdf": plan.config.pdf,
        }),
    );
    metadata.insert(
        "toolchain".to_owned(),
        json!({
            "node": toolchain.node_version,
            "browser": toolchain.browser_name,
        }),
    );
    metadata.insert(
        "adapter".to_owned(),
        json!({
            "name": "playwright-web",
            "version": PLAYWRIGHT_WEB_ADAPTER_VERSION,
            "protocol_version": RENDERER_PROTOCOL_VERSION,
        }),
    );
    RenderManifest {
        manifest_version: MANIFEST_VERSION,
        request_id: request.request_id,
        adapter: adapter_descriptor(),
        source_commit: request.project.source_commit.clone(),
        generated_at: generated_at(),
        variants,
        artifacts: Vec::new(),
        warnings: Vec::new(),
        metadata,
    }
}

#[allow(clippy::too_many_lines)]
fn render_manifest(
    request: &RenderRequest,
    plan: &ValidatedPlan,
    toolchain: &ResolvedToolchain,
    driver: DriverResult,
) -> Result<RenderManifest, AdapterFailure> {
    if request.variants.is_empty() {
        return Err(AdapterFailure::new(
            RendererErrorCode::ConfigInvalid,
            "At least one variant is required.",
        ));
    }
    let output_root =
        fs::canonicalize(plan.workspace_root.join(&request.output_dir)).map_err(|_| {
            AdapterFailure::new(
                RendererErrorCode::ArtifactIoFailed,
                "Output directory is unavailable.",
            )
        })?;
    if !output_root.is_dir() || !output_root.starts_with(&plan.workspace_root) {
        return Err(AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Output directory escapes the render workspace.",
        ));
    }
    let actual_files = scan_out_tree(&output_root)?;

    let mut declared: BTreeMap<String, (DriverRole, Option<String>)> = BTreeMap::new();
    let variant_ids: BTreeSet<String> = request
        .variants
        .iter()
        .map(|variant| variant.id.clone())
        .collect();
    for file in &driver.files {
        if validate_relative_posix_path(&file.path, false).is_err() {
            return Err(AdapterFailure::new(
                RendererErrorCode::ManifestInvalid,
                "Adapter helper emitted an unsafe artifact path.",
            ));
        }
        if declared
            .insert(file.path.clone(), (file.role, file.variant_id.clone()))
            .is_some()
        {
            return Err(AdapterFailure::new(
                RendererErrorCode::ManifestInvalid,
                "Adapter helper emitted duplicate artifact paths.",
            ));
        }
        if let Some(variant_id) = &file.variant_id
            && !variant_ids.contains(variant_id)
        {
            return Err(AdapterFailure::new(
                RendererErrorCode::ManifestInvalid,
                "Adapter helper emitted an artifact for an unknown variant.",
            ));
        }
    }
    if actual_files.len() != declared.len() {
        return Err(AdapterFailure::new(
            RendererErrorCode::ManifestInvalid,
            "Output directory contains undeclared files.",
        ));
    }
    for path in declared.keys() {
        if !actual_files.contains_key(path) {
            return Err(AdapterFailure::new(
                RendererErrorCode::ArtifactIoFailed,
                "A declared artifact is missing from the output directory.",
            ));
        }
    }

    let policy = RendererSanitizerPolicy::default();
    let max_artifact_bytes =
        usize::try_from(request.limits.max_artifact_bytes).unwrap_or(usize::MAX);
    let max_total_bytes = request.limits.max_total_artifact_bytes;
    let max_artifacts = usize::try_from(request.limits.max_artifacts).unwrap_or(usize::MAX);
    let mut artifacts = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    for warning in &driver.warnings {
        push_warning(&mut warnings, warning);
    }
    let mut total_bytes = 0u64;
    for (relative, (role, variant_id)) in &declared {
        if artifacts.len() >= max_artifacts {
            return Err(AdapterFailure::new(
                RendererErrorCode::ArtifactIoFailed,
                "Render output exceeds max_artifacts.",
            ));
        }
        let (kind, mime) = artifact_kind(*role, relative)?;
        let path = actual_files.get(relative).ok_or_else(|| {
            AdapterFailure::new(
                RendererErrorCode::ArtifactIoFailed,
                "A declared artifact is missing from the output directory.",
            )
        })?;
        let metadata = fs::symlink_metadata(path).map_err(|_| {
            AdapterFailure::new(
                RendererErrorCode::ArtifactIoFailed,
                "Output artifact is unreadable.",
            )
        })?;
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(AdapterFailure::new(
                RendererErrorCode::ManifestInvalid,
                "Output artifact is not a regular file.",
            ));
        }
        if metadata.len() > request.limits.max_artifact_bytes {
            return Err(AdapterFailure::new(
                RendererErrorCode::ArtifactIoFailed,
                "Artifact exceeds max_artifact_bytes.",
            ));
        }
        let raw = fs::read(path).map_err(|_| {
            AdapterFailure::new(
                RendererErrorCode::ArtifactIoFailed,
                "Output artifact is unreadable.",
            )
        })?;
        if kind == RenderArtifactKind::Screenshot
            && !raw.starts_with(&[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])
        {
            return Err(AdapterFailure::new(
                RendererErrorCode::ManifestInvalid,
                "Screenshot artifact is not a PNG image.",
            ));
        }
        if kind == RenderArtifactKind::Pdf && !raw.starts_with(b"%PDF-") {
            return Err(AdapterFailure::new(
                RendererErrorCode::ManifestInvalid,
                "PDF artifact is not a valid PDF document.",
            ));
        }
        let (bytes, sanitizer_warnings) =
            sanitize_artifact_bytes(relative, raw, &policy, max_artifact_bytes)?;
        for warning in sanitizer_warnings {
            push_warning(&mut warnings, &format!("{relative}: {warning}"));
        }
        if bytes.len() > max_artifact_bytes {
            return Err(AdapterFailure::new(
                RendererErrorCode::ArtifactIoFailed,
                "Sanitized artifact exceeds max_artifact_bytes.",
            ));
        }
        fs::write(path, &bytes).map_err(|_| {
            AdapterFailure::new(
                RendererErrorCode::ArtifactIoFailed,
                "Failed to write sanitized artifact.",
            )
        })?;
        let readback = fs::read(path).map_err(|_| {
            AdapterFailure::new(
                RendererErrorCode::ArtifactIoFailed,
                "Written artifact could not be verified.",
            )
        })?;
        let sha256 = sha256_wire(&readback);
        verify_artifact_bytes(
            &readback,
            &ArtifactDigestExpectation {
                sha256: &sha256,
                size_bytes: readback.len() as u64,
            },
        )
        .map_err(|_| {
            AdapterFailure::new(
                RendererErrorCode::HashMismatch,
                "Written artifact hash verification failed.",
            )
        })?;
        let size_bytes = u64::try_from(readback.len()).unwrap_or(u64::MAX);
        total_bytes = total_bytes.saturating_add(size_bytes);
        if total_bytes > max_total_bytes {
            return Err(AdapterFailure::new(
                RendererErrorCode::ArtifactIoFailed,
                "Render output exceeds max_total_artifact_bytes.",
            ));
        }
        artifacts.push(RenderArtifact {
            path: relative.clone(),
            kind,
            mime: mime.to_owned(),
            sha256: atrium_contracts::ids::Sha256Hash::parse(&sha256).map_err(|_| {
                AdapterFailure::new(
                    RendererErrorCode::HashMismatch,
                    "Artifact hash formatting failed.",
                )
            })?,
            size_bytes,
            variant_id: variant_id.clone(),
        });
    }
    artifacts.sort_by(|left, right| left.path.cmp(&right.path));

    let mut driver_variants: BTreeMap<String, DriverVariant> = BTreeMap::new();
    for variant in driver.variants {
        if driver_variants
            .insert(variant.id.clone(), variant)
            .is_some()
        {
            return Err(AdapterFailure::new(
                RendererErrorCode::ManifestInvalid,
                "Adapter helper emitted duplicate variant results.",
            ));
        }
    }
    if driver_variants.len() != request.variants.len() {
        return Err(AdapterFailure::new(
            RendererErrorCode::ManifestInvalid,
            "Adapter helper emitted an unexpected variant count.",
        ));
    }
    let mut variant_manifests = Vec::new();
    for variant in &request.variants {
        let Some(result) = driver_variants.remove(&variant.id) else {
            return Err(AdapterFailure::new(
                RendererErrorCode::ManifestInvalid,
                "Adapter helper is missing a requested variant.",
            ));
        };
        if validate_relative_posix_path(&result.preview_path, false).is_err() {
            return Err(AdapterFailure::new(
                RendererErrorCode::ManifestInvalid,
                "Variant preview path is unsafe.",
            ));
        }
        if !matches!(
            declared.get(&result.preview_path),
            Some((DriverRole::PreviewHtml, Some(variant_id))) if variant_id == &variant.id
        ) {
            return Err(AdapterFailure::new(
                RendererErrorCode::ManifestInvalid,
                "Variant preview path is not declared as preview HTML.",
            ));
        }
        if let Some(screenshot) = result.screenshot_path.as_deref()
            && (validate_relative_posix_path(screenshot, false).is_err()
                || !matches!(
                    declared.get(screenshot),
                    Some((DriverRole::Screenshot, Some(variant_id))) if variant_id == &variant.id
                ))
        {
            return Err(AdapterFailure::new(
                RendererErrorCode::ManifestInvalid,
                "Variant screenshot path is not declared as a screenshot.",
            ));
        }
        let mut artifact_paths: Vec<String> = declared
            .iter()
            .filter(|(_, (_, variant_id))| variant_id.as_deref() == Some(variant.id.as_str()))
            .map(|(path, _)| path.clone())
            .collect();
        artifact_paths.sort();
        variant_manifests.push(RenderVariantManifest {
            id: variant.id.clone(),
            name: variant.name.clone(),
            viewport: variant.viewport.clone(),
            route: variant.route.clone(),
            preview_path: result.preview_path,
            screenshot_path: result.screenshot_path,
            artifact_paths,
            warnings: Vec::new(),
        });
    }

    let mut metadata = Metadata::new();
    metadata.insert(
        "build".to_owned(),
        json!({
            "profile": plan.config.profile.as_str(),
            "source_build": plan.config.profile != WebProfile::Static,
            "tailwind_from_source": plan.config.tailwind.is_some(),
            "tailwind_generator": plan.config.tailwind.as_ref().map(|tailwind| {
                tailwind
                    .generator
                    .unwrap_or(if tailwind.script.is_some() {
                        TailwindGenerator::Script
                    } else {
                        TailwindGenerator::Cli
                    })
                    .as_str()
            }),
            "entry": plan.config.entry.as_str(),
            "base_path": plan.config.base_path.as_deref().unwrap_or("/"),
            "screenshot_mode": plan.config.screenshot_mode.as_str(),
            "pdf": plan.config.pdf,
        }),
    );
    metadata.insert(
        "toolchain".to_owned(),
        json!({
            "node": toolchain.node_version,
            "browser": toolchain.browser_name,
            "browser_version": driver.toolchain.browser_version,
        }),
    );
    metadata.insert(
        "adapter".to_owned(),
        json!({
            "name": "playwright-web",
            "version": PLAYWRIGHT_WEB_ADAPTER_VERSION,
            "protocol_version": RENDERER_PROTOCOL_VERSION,
        }),
    );
    Ok(RenderManifest {
        manifest_version: MANIFEST_VERSION,
        request_id: request.request_id,
        adapter: adapter_descriptor(),
        source_commit: request.project.source_commit.clone(),
        generated_at: generated_at(),
        variants: variant_manifests,
        artifacts,
        warnings,
        metadata,
    })
}

fn run() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--version" || arg == "-V") {
        println!(
            "atrium-renderer-playwright-web {PLAYWRIGHT_WEB_ADAPTER_VERSION} (protocol {RENDERER_PROTOCOL_VERSION})"
        );
        return ExitCode::SUCCESS;
    }
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!(
            "atrium-renderer-playwright-web {PLAYWRIGHT_WEB_ADAPTER_VERSION}: renderer protocol v1 headless browser adapter"
        );
        return ExitCode::SUCCESS;
    }
    let request = match read_request() {
        Ok(request) => request,
        Err(failure) => return emit_failure(failure),
    };
    if request.protocol_version != RENDERER_PROTOCOL_VERSION {
        let mut details = serde_json::Map::new();
        details.insert(
            "reason".to_owned(),
            serde_json::Value::String("protocol_unsupported".to_owned()),
        );
        details.insert(
            "requested".to_owned(),
            serde_json::Value::from(request.protocol_version),
        );
        details.insert("supported".to_owned(), json!([RENDERER_PROTOCOL_VERSION]));
        return emit_failure(AdapterFailure::with_details(
            RendererErrorCode::ProtocolError,
            "Unsupported renderer protocol version.",
            details,
        ));
    }
    if request.adapter != RendererAdapter::PlaywrightWeb {
        return emit_failure(AdapterFailure::new(
            RendererErrorCode::ProtocolError,
            "Request was routed to the wrong adapter.",
        ));
    }
    if request.validate().is_err() {
        return emit_failure(AdapterFailure::new(
            RendererErrorCode::ConfigInvalid,
            "Render request failed validation.",
        ));
    }
    let config = match parse_config(&request) {
        Ok(config) => config,
        Err(failure) => return emit_failure(failure),
    };
    let plan = match validate_plan(&request, config) {
        Ok(plan) => plan,
        Err(failure) => return emit_failure(failure),
    };
    let redactor = workspace_redactor(&plan);
    emit_progress(RenderPhase::Validate, 10.0);
    let toolchain = match resolve_toolchain(&plan.config) {
        Ok(toolchain) => toolchain,
        Err(failure) => return emit_failure(failure),
    };
    emit_progress(RenderPhase::Validate, 100.0);
    match request.action {
        RenderAction::Validate => {
            emit_progress(RenderPhase::Normalize, 100.0);
            let manifest = validate_manifest(&request, &plan, &toolchain);
            emit_log_redacted(
                LogLevel::Info,
                "playwright-web validated project profile and toolchain",
                &redactor,
            );
            emit_result(manifest)
        }
        RenderAction::Render => match run_driver(&request, &plan, &toolchain, &redactor) {
            Ok(DriverOutcome::Error(error)) => {
                emit(&AdapterMessage::Error { error });
                ExitCode::SUCCESS
            }
            Ok(DriverOutcome::Result(driver)) => {
                emit_progress(RenderPhase::Normalize, 95.0);
                match render_manifest(&request, &plan, &toolchain, driver) {
                    Ok(manifest) => {
                        emit_progress(RenderPhase::Normalize, 100.0);
                        emit_log_redacted(
                            LogLevel::Info,
                            &format!(
                                "playwright-web rendered {} variants with {} artifacts",
                                manifest.variants.len(),
                                manifest.artifacts.len()
                            ),
                            &redactor,
                        );
                        emit_result(manifest)
                    }
                    Err(failure) => emit_failure(failure),
                }
            }
            Err(failure) => emit_failure(failure),
        },
    }
}

fn main() -> ExitCode {
    run()
}
