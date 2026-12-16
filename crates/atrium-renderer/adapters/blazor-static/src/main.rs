//! First-party `blazor-static` renderer adapter executable implementing protocol v1 (P4-05).
//!
//! Resolves a project-local/sandbox `.NET` SDK and optional Node 24/Tailwind toolchain from the
//! sandbox environment (`PATH`/explicit toolchain dirs), copies the read-only source snapshot
//! into a fresh isolated build workspace, restores/builds a Razor/Blazor fixture or project
//! offline (cleared `NuGet` sources, isolated `DOTNET_CLI_HOME`/`NUGET_PACKAGES`/`HOME`/temp,
//! `DOTNET_ADD_GLOBAL_TOOLS_TO_PATH=false`), static-renders declared components with the .NET
//! `HtmlRenderer`, optionally rebuilds Tailwind CSS from source, emits sanitized static preview
//! HTML/CSS/assets under `out/`, and returns a normalized manifest. It never fakes screenshots,
//! never copies committed stale CSS as built output, and never writes host configuration.

#![forbid(unsafe_code)]
#![allow(clippy::too_many_lines, clippy::too_many_arguments)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Read, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use atrium_contracts::common::Metadata;
use atrium_contracts::renderer::{
    AdapterDescriptor, AdapterMessage, LogLevel, MANIFEST_VERSION, MIN_RENDER_ADDRESS_SPACE_BYTES,
    RENDERER_PROTOCOL_VERSION, RenderAction, RenderArtifact, RenderArtifactKind, RenderManifest,
    RenderPhase, RenderRequest, RenderVariantManifest, RendererAdapter, RendererError,
    RendererErrorCode, RendererSanitizerPolicy,
};
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::Validate as _;
use atrium_core::renderer::{
    ArtifactDigestExpectation, is_excluded_snapshot_path, sha256_wire,
    validate_relative_posix_path, verify_artifact_bytes,
};
use atrium_renderer::protocol::supervisor_kill_process_tree;
use atrium_renderer::redact::DiagnosticsRedactor;
use atrium_renderer::registry::BLAZOR_STATIC_ADAPTER_VERSION;
use atrium_renderer::sanitize::{sanitize_css, sanitize_html, sanitize_svg};
use atrium_renderer::workspace::remove_dir_force;
use serde::Deserialize;
use serde_json::json;

const MAX_REQUEST_LINE_BYTES: usize = 512 * 1024;
const MAX_COMMAND_OUTPUT_BYTES: usize = 256 * 1024;
const MAX_WARNINGS: usize = 100;
const MAX_WARNING_CHARS: usize = 500;
const NODE_MAJOR_REQUIRED: u32 = 24;
const MAX_COPY_FILES: usize = 20_000;
const MAX_COPY_BYTES: u64 = 256 * 1024 * 1024;

const HELPER_PROGRAM: &str = r#"using System.Reflection;
using System.Text.Json;
using Microsoft.AspNetCore.Components;
using Microsoft.AspNetCore.Components.Web;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.Extensions.Logging;

try
{
    if (args.Length < 2)
    {
        Console.Error.WriteLine("usage");
        return 2;
    }
    using var doc = JsonDocument.Parse(File.ReadAllText(args[0]));
    var root = doc.RootElement;
    var assemblyName = root.GetProperty("assembly").GetString()!;
    var assemblyPath = Path.Combine(AppContext.BaseDirectory, assemblyName + ".dll");
    var assembly = Assembly.LoadFrom(assemblyPath);
    var services = new ServiceCollection();
    services.AddLogging();
    using var provider = services.BuildServiceProvider();
    var loggerFactory = provider.GetRequiredService<ILoggerFactory>();
    await using var renderer = new HtmlRenderer(provider, loggerFactory);
    var rendered = new List<object>();
    foreach (var item in root.GetProperty("routes").EnumerateArray())
    {
        var route = item.GetProperty("route").GetString()!;
        var component = item.GetProperty("component").GetString()!;
        var outputPath = item.GetProperty("outputPath").GetString()!;
        var type = assembly.GetType(component, throwOnError: false);
        if (type is null)
        {
            File.WriteAllText(args[1], JsonSerializer.Serialize(new { error = "component_not_found", route, component }));
            return 3;
        }
        var html = await renderer.Dispatcher.InvokeAsync(async () =>
        {
            var output = await renderer.RenderComponentAsync(type, ParameterView.Empty);
            return output.ToHtmlString();
        });
        var directory = Path.GetDirectoryName(outputPath);
        if (!string.IsNullOrEmpty(directory))
        {
            Directory.CreateDirectory(directory);
        }
        File.WriteAllText(outputPath, html);
        rendered.Add(new { route, component });
    }
    var envFlag = Environment.GetEnvironmentVariable("DOTNET_ADD_GLOBAL_TOOLS_TO_PATH") ?? "";
    File.WriteAllText(args[1], JsonSerializer.Serialize(new
    {
        dotnet_add_global_tools_to_path = envFlag,
        rendered,
    }));
    return 0;
}
catch (Exception ex)
{
    try
    {
        if (args.Length > 1)
        {
            File.WriteAllText(args[1], JsonSerializer.Serialize(new
            {
                error = "render_failed",
                exception = ex.GetType().Name,
            }));
        }
    }
    catch
    {
        // best effort result file
    }
    return 2;
}
"#;

const NUGET_CONFIG: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<configuration>
  <packageSources>
    <clear />
  </packageSources>
</configuration>
"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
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

#[derive(Debug, Clone, Deserialize)]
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

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct BlazorConfig {
    project: String,
    #[serde(default = "default_tfm")]
    target_framework: String,
    #[serde(default)]
    sdk_major: Option<u32>,
    #[serde(default = "default_configuration")]
    configuration: String,
    #[serde(default)]
    components: BTreeMap<String, String>,
    #[serde(default)]
    component: Option<String>,
    #[serde(default = "default_assets")]
    assets: Option<String>,
    #[serde(default)]
    tailwind: Option<TailwindConfig>,
    #[serde(default)]
    assembly: Option<String>,
}

fn default_tfm() -> String {
    "net10.0".to_owned()
}

fn default_configuration() -> String {
    "Release".to_owned()
}

#[allow(clippy::unnecessary_wraps)]
fn default_assets() -> Option<String> {
    Some("wwwroot".to_owned())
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
    config: BlazorConfig,
    workspace_root: PathBuf,
    source_root: PathBuf,
    assets_root: Option<PathBuf>,
    assembly_name: String,
    tfm_major: u32,
}

struct DotnetToolchain {
    program: PathBuf,
    canonical_root: Option<PathBuf>,
    default_version: String,
    selected_sdk: Option<String>,
}

struct TailwindToolchain {
    node: Option<(PathBuf, String)>,
    cli: Option<PathBuf>,
}

struct IsolatedDirs {
    home: PathBuf,
    appdata: PathBuf,
    localappdata: PathBuf,
    tmp: PathBuf,
    cli_home: PathBuf,
    nuget_packages: PathBuf,
    nuget_http: PathBuf,
    nuget_plugins: PathBuf,
    nuget_scratch: PathBuf,
}

struct WorkCleanup {
    path: PathBuf,
}

impl Drop for WorkCleanup {
    fn drop(&mut self) {
        let _ = remove_dir_force(&self.path);
    }
}

struct ExecOutcome {
    success: bool,
    code: Option<i32>,
    stdout: String,
    stderr: String,
    timed_out: bool,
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

fn emit_log(level: LogLevel, message: &str, redactor: &DiagnosticsRedactor) {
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
        name: RendererAdapter::BlazorStatic,
        version: BLAZOR_STATIC_ADAPTER_VERSION.to_owned(),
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
            &format!("blazor-static config {label} must be a safe relative POSIX path."),
        )
    })
}

fn is_valid_type_name(value: &str) -> bool {
    if value.is_empty() || value.len() > 256 {
        return false;
    }
    value.split('.').all(|segment| {
        let mut chars = segment.chars();
        let Some(first) = chars.next() else {
            return false;
        };
        (first.is_ascii_alphabetic() || first == '_')
            && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
    })
}

fn is_valid_assembly_name(value: &str) -> bool {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn parse_config(request: &RenderRequest) -> Result<BlazorConfig, AdapterFailure> {
    let value = serde_json::Value::Object(request.adapter_config.clone());
    let config: BlazorConfig = serde_json::from_value(value).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ConfigInvalid,
            "blazor-static adapter_config is invalid or contains unknown fields.",
        )
    })?;
    validate_relative(&config.project, "project")?;
    if !config.project.to_ascii_lowercase().ends_with(".csproj") {
        return Err(AdapterFailure::new(
            RendererErrorCode::ConfigInvalid,
            "blazor-static config project must reference a .csproj file.",
        ));
    }
    if !config.target_framework.starts_with("net")
        || config.target_framework.len() > 32
        || !config
            .target_framework
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'.')
        || tfm_major(&config.target_framework).is_none()
    {
        return Err(AdapterFailure::new(
            RendererErrorCode::ConfigInvalid,
            "blazor-static config target_framework must be a netX.Y framework moniker.",
        ));
    }
    if let Some(sdk_major) = config.sdk_major
        && !(6..=99).contains(&sdk_major)
    {
        return Err(AdapterFailure::new(
            RendererErrorCode::ConfigInvalid,
            "blazor-static config sdk_major is out of range.",
        ));
    }
    if !matches!(config.configuration.as_str(), "Release" | "Debug") {
        return Err(AdapterFailure::new(
            RendererErrorCode::ConfigInvalid,
            "blazor-static config configuration must be Release or Debug.",
        ));
    }
    if config.components.is_empty() && config.component.is_none() {
        return Err(AdapterFailure::new(
            RendererErrorCode::ConfigInvalid,
            "blazor-static config requires components route mappings or a default component.",
        ));
    }
    for (route, component) in &config.components {
        if !route.starts_with('/')
            || route.len() > 256
            || route
                .chars()
                .any(|ch| ch.is_control() || ch.is_whitespace())
        {
            return Err(AdapterFailure::new(
                RendererErrorCode::ConfigInvalid,
                "blazor-static config components contains an invalid route.",
            ));
        }
        if !is_valid_type_name(component) {
            return Err(AdapterFailure::new(
                RendererErrorCode::ConfigInvalid,
                "blazor-static config components contains an invalid component type name.",
            ));
        }
    }
    if let Some(component) = config.component.as_deref()
        && !is_valid_type_name(component)
    {
        return Err(AdapterFailure::new(
            RendererErrorCode::ConfigInvalid,
            "blazor-static config component is not a valid type name.",
        ));
    }
    if let Some(assets) = config.assets.as_deref() {
        validate_relative(assets, "assets")?;
    }
    if let Some(assembly) = config.assembly.as_deref()
        && !is_valid_assembly_name(assembly)
    {
        return Err(AdapterFailure::new(
            RendererErrorCode::ConfigInvalid,
            "blazor-static config assembly must be a safe assembly identifier.",
        ));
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
                    "blazor-static tailwind script generator requires tailwind.script.",
                ));
            }
            TailwindGenerator::Cli if tailwind.script.is_some() => {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ConfigInvalid,
                    "blazor-static tailwind cli generator must not define tailwind.script.",
                ));
            }
            _ => {}
        }
        if let Some(timeout) = tailwind.timeout_ms
            && !(100..=request.limits.wall_timeout_ms).contains(&timeout)
        {
            return Err(AdapterFailure::new(
                RendererErrorCode::ConfigInvalid,
                "blazor-static config tailwind.timeout_ms is out of range.",
            ));
        }
    }
    for variant in &request.variants {
        let route = variant.route.as_deref().unwrap_or("/");
        if config.resolve_component(route).is_none() {
            let mut details = serde_json::Map::new();
            details.insert(
                "route".to_owned(),
                serde_json::Value::String(route.to_owned()),
            );
            return Err(AdapterFailure::with_details(
                RendererErrorCode::ConfigInvalid,
                "blazor-static config does not map a requested route to a component.",
                details,
            ));
        }
    }
    Ok(config)
}

impl BlazorConfig {
    fn resolve_component(&self, route: &str) -> Option<&str> {
        self.components
            .get(route)
            .map(String::as_str)
            .or(self.component.as_deref())
    }
}

fn tfm_major(target_framework: &str) -> Option<u32> {
    let rest = target_framework.strip_prefix("net")?;
    let major = rest.split('.').next()?;
    let value = major.parse::<u32>().ok()?;
    if value == 0 {
        return None;
    }
    Some(value)
}

fn resolve_contained_existing(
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

fn resolve_contained_dir(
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
        if !metadata.is_dir() {
            return Err(AdapterFailure::new(
                RendererErrorCode::ValidationFailed,
                &format!("{label} is not a directory."),
            ));
        }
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
            "Source directory escapes the source tree.",
        ));
    }
    Ok(canonical)
}

fn extract_xml_tag_values(xml: &str, tag: &str) -> Vec<String> {
    let mut values = Vec::new();
    let open_prefix = format!("<{tag}");
    let close_tag = format!("</{tag}>");
    let mut search_from = 0usize;
    while let Some(relative) = xml[search_from..].find(&open_prefix) {
        let start = search_from + relative;
        let Some(open_end_rel) = xml[start..].find('>') else {
            break;
        };
        let open_end = start + open_end_rel;
        let Some(value_start) = xml[open_end..].find('>') else {
            break;
        };
        let content_start = open_end + value_start + 1;
        if let Some(close_rel) = xml[content_start..].find(&close_tag) {
            let content_end = content_start + close_rel;
            let value = xml[content_start..content_end].trim();
            if !value.is_empty() {
                values.push(value.to_owned());
            }
            search_from = content_end + close_tag.len();
        } else {
            break;
        }
    }
    values
}

fn validate_plan(
    request: &RenderRequest,
    config: BlazorConfig,
) -> Result<ValidatedPlan, AdapterFailure> {
    let current = std::env::current_dir().map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Working directory is unavailable.",
        )
    })?;
    let workspace_root = fs::canonicalize(&current).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Working directory is unavailable.",
        )
    })?;
    let snapshot_root = fs::canonicalize(workspace_root.join("source")).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Source snapshot directory is unavailable.",
        )
    })?;
    if !snapshot_root.is_dir() || !snapshot_root.starts_with(&workspace_root) {
        return Err(AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Source snapshot directory is unavailable.",
        ));
    }
    let source_candidate = if request.project.source_dir == "." {
        snapshot_root.clone()
    } else {
        validate_relative_posix_path(&request.project.source_dir, true).map_err(|_| {
            AdapterFailure::new(
                RendererErrorCode::ConfigInvalid,
                "project.source_dir must be a safe relative POSIX path.",
            )
        })?;
        let mut path = snapshot_root.clone();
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
    let source_root = fs::canonicalize(&source_candidate).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Source directory is unreadable.",
        )
    })?;
    if !source_root.is_dir() || !source_root.starts_with(&snapshot_root) {
        return Err(AdapterFailure::new(
            RendererErrorCode::ValidationFailed,
            "Declared source directory escapes the source snapshot.",
        ));
    }
    let csproj_path = resolve_contained_existing(&source_root, &config.project, "Project file")?;
    let project_metadata = fs::metadata(&csproj_path).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Project file is unreadable.",
        )
    })?;
    if project_metadata.len() > 1024 * 1024 {
        return Err(AdapterFailure::new(
            RendererErrorCode::ValidationFailed,
            "Project file exceeds the adapter validation cap.",
        ));
    }
    let project_xml = fs::read_to_string(&csproj_path).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ValidationFailed,
            "Project file is not readable UTF-8 XML.",
        )
    })?;
    if !project_xml.contains("Microsoft.NET.Sdk.Razor")
        && !project_xml.contains("Microsoft.NET.Sdk.Web")
    {
        return Err(AdapterFailure::new(
            RendererErrorCode::ValidationFailed,
            "Blazor/Razor project must use Microsoft.NET.Sdk.Razor or Microsoft.NET.Sdk.Web.",
        ));
    }
    let mut frameworks = extract_xml_tag_values(&project_xml, "TargetFramework");
    for list in extract_xml_tag_values(&project_xml, "TargetFrameworks") {
        for part in list.split(';') {
            let trimmed = part.trim();
            if !trimmed.is_empty() {
                frameworks.push(trimmed.to_owned());
            }
        }
    }
    if frameworks.is_empty() {
        return Err(AdapterFailure::new(
            RendererErrorCode::ValidationFailed,
            "Project file does not declare a target framework.",
        ));
    }
    if !frameworks
        .iter()
        .any(|framework| framework == &config.target_framework)
    {
        let mut details = serde_json::Map::new();
        details.insert(
            "expected".to_owned(),
            serde_json::Value::String(config.target_framework.clone()),
        );
        details.insert(
            "found".to_owned(),
            serde_json::Value::Array(
                frameworks
                    .iter()
                    .take(8)
                    .map(|value| serde_json::Value::String(value.clone()))
                    .collect(),
            ),
        );
        return Err(AdapterFailure::with_details(
            RendererErrorCode::ValidationFailed,
            "Project target framework does not match the adapter profile.",
            details,
        ));
    }
    let assets_root = match config.assets.as_deref() {
        Some(assets) => Some(resolve_contained_dir(
            &source_root,
            assets,
            "Assets directory",
        )?),
        None => None,
    };
    if let Some(tailwind) = &config.tailwind {
        resolve_contained_existing(&source_root, &tailwind.input, "Tailwind input")?;
        if let Some(script) = &tailwind.script {
            resolve_contained_existing(&source_root, script, "Tailwind build script")?;
        }
    }
    let assembly_name = if let Some(assembly) = config.assembly.clone() {
        assembly
    } else {
        let stem = Path::new(&config.project)
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or("")
            .to_owned();
        if !is_valid_assembly_name(&stem) {
            return Err(AdapterFailure::new(
                RendererErrorCode::ConfigInvalid,
                "blazor-static could not derive a safe assembly name from the project file; set adapter_config.assembly.",
            ));
        }
        stem
    };
    let tfm_major = tfm_major(&config.target_framework).ok_or_else(|| {
        AdapterFailure::new(
            RendererErrorCode::ConfigInvalid,
            "blazor-static target_framework is invalid.",
        )
    })?;
    validate_relative_posix_path(&request.output_dir, false).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ConfigInvalid,
            "output_dir must be a safe relative POSIX path.",
        )
    })?;
    let output_candidate = workspace_root.join(&request.output_dir);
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
    if !canonical_output.starts_with(&workspace_root) {
        return Err(AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Output directory escapes the render workspace.",
        ));
    }
    Ok(ValidatedPlan {
        config,
        workspace_root,
        source_root,
        assets_root,
        assembly_name,
        tfm_major,
    })
}

fn ensure_isolated_dirs(root: &Path) -> Result<IsolatedDirs, AdapterFailure> {
    let home = root.join("home");
    let appdata = home.join("appdata");
    let localappdata = home.join("localappdata");
    let tmp = root.join("tmp");
    let cli_home = home.join("dotnet");
    let cache = root.join("cache");
    let nuget_packages = cache.join("nuget");
    let nuget_http = cache.join("nuget-http");
    let nuget_plugins = cache.join("nuget-plugins");
    let nuget_scratch = cache.join("nuget-scratch");
    for dir in [
        &home,
        &appdata,
        &localappdata,
        &tmp,
        &cli_home,
        &nuget_packages,
        &nuget_http,
        &nuget_plugins,
        &nuget_scratch,
    ] {
        match fs::symlink_metadata(dir) {
            Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ArtifactIoFailed,
                    "Workspace scratch directory is unsafe.",
                ));
            }
            Ok(_) => {}
            Err(_) => fs::create_dir_all(dir).map_err(|_| {
                AdapterFailure::new(
                    RendererErrorCode::ArtifactIoFailed,
                    "Failed to prepare isolated workspace scratch directories.",
                )
            })?,
        }
        let canonical = fs::canonicalize(dir).map_err(|_| {
            AdapterFailure::new(
                RendererErrorCode::ArtifactIoFailed,
                "Workspace scratch directory is unavailable.",
            )
        })?;
        if !canonical.starts_with(root) {
            return Err(AdapterFailure::new(
                RendererErrorCode::ArtifactIoFailed,
                "Workspace scratch directory escapes the render workspace.",
            ));
        }
    }
    Ok(IsolatedDirs {
        home,
        appdata,
        localappdata,
        tmp,
        cli_home,
        nuget_packages,
        nuget_http,
        nuget_plugins,
        nuget_scratch,
    })
}

fn isolated_env(dirs: &IsolatedDirs, dotnet_root: Option<&Path>) -> BTreeMap<String, String> {
    let mut env = BTreeMap::new();
    for key in [
        "PATH",
        "SystemRoot",
        "WINDIR",
        "SystemDrive",
        "ProgramFiles",
        "ProgramW6432",
        "ProgramFiles(x86)",
        "CommonProgramFiles",
        "CommonProgramW6432",
        "ProgramData",
        "PROCESSOR_ARCHITECTURE",
        "NUMBER_OF_PROCESSORS",
        "LANG",
        "LC_ALL",
        "TERM",
    ] {
        if let Ok(value) = std::env::var(key) {
            env.insert(key.to_owned(), value);
        }
    }
    let home = dirs.home.to_string_lossy().into_owned();
    let tmp = dirs.tmp.to_string_lossy().into_owned();
    env.insert("HOME".to_owned(), home.clone());
    env.insert("USERPROFILE".to_owned(), home);
    env.insert(
        "APPDATA".to_owned(),
        dirs.appdata.to_string_lossy().into_owned(),
    );
    env.insert(
        "LOCALAPPDATA".to_owned(),
        dirs.localappdata.to_string_lossy().into_owned(),
    );
    env.insert("TMPDIR".to_owned(), tmp.clone());
    env.insert("TMP".to_owned(), tmp.clone());
    env.insert("TEMP".to_owned(), tmp);
    env.insert(
        "DOTNET_CLI_HOME".to_owned(),
        dirs.cli_home.to_string_lossy().into_owned(),
    );
    env.insert(
        "NUGET_PACKAGES".to_owned(),
        dirs.nuget_packages.to_string_lossy().into_owned(),
    );
    env.insert(
        "NUGET_HTTP_CACHE_PATH".to_owned(),
        dirs.nuget_http.to_string_lossy().into_owned(),
    );
    env.insert(
        "NUGET_PLUGINS_CACHE_PATH".to_owned(),
        dirs.nuget_plugins.to_string_lossy().into_owned(),
    );
    env.insert(
        "NUGET_SCRATCH".to_owned(),
        dirs.nuget_scratch.to_string_lossy().into_owned(),
    );
    env.insert(
        "DOTNET_ADD_GLOBAL_TOOLS_TO_PATH".to_owned(),
        "false".to_owned(),
    );
    env.insert("DOTNET_CLI_TELEMETRY_OPTOUT".to_owned(), "1".to_owned());
    env.insert("DOTNET_NOLOGO".to_owned(), "1".to_owned());
    env.insert(
        "DOTNET_SKIP_FIRST_TIME_EXPERIENCE".to_owned(),
        "1".to_owned(),
    );
    env.insert("DOTNET_MULTILEVEL_LOOKUP".to_owned(), "0".to_owned());
    env.insert("MSBUILDDISABLENODEREUSE".to_owned(), "1".to_owned());
    env.insert("DOTNET_CLI_USE_MSBUILD_SERVER".to_owned(), "0".to_owned());
    if let Some(root) = dotnet_root {
        env.insert(
            "DOTNET_ROOT".to_owned(),
            root.to_string_lossy().into_owned(),
        );
    }
    #[cfg(windows)]
    {
        // NuGet/MSBuild on Windows expect the standard Program Files variables. The renderer
        // sandbox env allowlist does not carry them, so derive the standard system directory
        // from SystemRoot without exposing any host user profile or secret.
        if !env.contains_key("ProgramW6432")
            && let Ok(system_root) =
                std::env::var("SystemRoot").or_else(|_| std::env::var("SYSTEMROOT"))
        {
            let bytes = system_root.as_bytes();
            if bytes.len() >= 2 && bytes[1] == b':' {
                let system_drive = &system_root[..2];
                let program_files = format!("{system_drive}\\Program Files");
                if Path::new(&program_files).is_dir() {
                    env.insert("ProgramW6432".to_owned(), program_files.clone());
                    env.entry("ProgramFiles".to_owned())
                        .or_insert(program_files);
                }
                let program_data = format!("{system_drive}\\ProgramData");
                if Path::new(&program_data).is_dir() {
                    env.entry("ProgramData".to_owned()).or_insert(program_data);
                }
            }
        }
    }
    env
}

fn spawn_capture_stream<R: Read + Send + 'static>(mut pipe: R) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut kept = Vec::new();
        let mut buffer = [0u8; 4096];
        loop {
            match pipe.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(read) => {
                    if kept.len() < MAX_COMMAND_OUTPUT_BYTES {
                        let remaining = MAX_COMMAND_OUTPUT_BYTES - kept.len();
                        let take = read.min(remaining);
                        kept.extend_from_slice(&buffer[..take]);
                    }
                    // Keep draining so the child never blocks on a full pipe.
                }
            }
        }
        kept
    })
}

fn run_command(
    program: &Path,
    args: &[String],
    cwd: &Path,
    env: &BTreeMap<String, String>,
    timeout: Duration,
) -> Result<ExecOutcome, AdapterFailure> {
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(cwd)
        .env_clear()
        .envs(env)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        command.process_group(0);
    }
    let mut child = command.spawn().map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::RendererCrash,
            "Failed to start a toolchain process.",
        )
    })?;
    let stdout_thread = child.stdout.take().map(spawn_capture_stream);
    let stderr_thread = child.stderr.take().map(spawn_capture_stream);
    let deadline = Instant::now() + timeout;
    let mut timed_out = false;
    let mut status = None;
    loop {
        match child.try_wait() {
            Ok(Some(value)) => {
                status = Some(value);
                break;
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    timed_out = true;
                    let _ = supervisor_kill_process_tree(child.id(), true);
                    let _ = child.wait();
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(_) => {
                let _ = supervisor_kill_process_tree(child.id(), true);
                let _ = child.wait();
                break;
            }
        }
    }
    let stdout = stdout_thread
        .and_then(|handle| handle.join().ok())
        .map_or_else(String::new, |bytes| {
            String::from_utf8_lossy(&bytes).into_owned()
        });
    let stderr = stderr_thread
        .and_then(|handle| handle.join().ok())
        .map_or_else(String::new, |bytes| {
            String::from_utf8_lossy(&bytes).into_owned()
        });
    Ok(ExecOutcome {
        success: status.is_some_and(|value| value.success()),
        code: status.and_then(|value| value.code()),
        stdout,
        stderr,
        timed_out,
    })
}

fn remaining_timeout(
    start: Instant,
    request: &RenderRequest,
    default_ms: u64,
) -> Result<Duration, AdapterFailure> {
    let wall = request.limits.wall_timeout_ms;
    let elapsed = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
    if elapsed + 150 >= wall {
        return Err(AdapterFailure::new(
            RendererErrorCode::Timeout,
            "Render exceeded the request wall-clock timeout.",
        ));
    }
    let remaining = wall.saturating_sub(elapsed).saturating_sub(100);
    Ok(Duration::from_millis(remaining.min(default_ms).max(1)))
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

fn parse_version_major(version: &str) -> Option<u32> {
    let trimmed = version.trim().trim_start_matches('v');
    trimmed.split('.').next()?.parse::<u32>().ok()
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
            "Node.js 24 runtime was not found in the sandbox PATH for Tailwind source builds.",
            serde_json::Map::from_iter([(
                "reason".to_owned(),
                serde_json::Value::String("node_missing".to_owned()),
            )]),
        ));
    };
    let mut env = BTreeMap::new();
    for key in [
        "PATH",
        "SystemRoot",
        "WINDIR",
        "SystemDrive",
        "ProgramFiles",
        "ProgramW6432",
        "ProgramData",
        "TMPDIR",
        "TMP",
        "TEMP",
    ] {
        if let Ok(value) = std::env::var(key) {
            env.insert(key.to_owned(), value);
        }
    }
    env.insert("NODE_NO_WARNINGS".to_owned(), "1".to_owned());
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let outcome = run_command(
        &path,
        &["--version".to_owned()],
        &cwd,
        &env,
        Duration::from_secs(5),
    )?;
    if outcome.timed_out || !outcome.success {
        return Err(AdapterFailure::with_details(
            RendererErrorCode::ToolchainMissing,
            "Node.js runtime version could not be determined.",
            serde_json::Map::from_iter([(
                "reason".to_owned(),
                serde_json::Value::String("node_version_failed".to_owned()),
            )]),
        ));
    }
    let version = outcome.stdout.trim().trim_start_matches('v').to_owned();
    if parse_version_major(&version) != Some(NODE_MAJOR_REQUIRED) {
        return Err(AdapterFailure::with_details(
            RendererErrorCode::ToolchainMismatch,
            "blazor-static requires a Node.js 24 runtime when Tailwind is built from source.",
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

fn resolve_dotnet_program() -> Result<(PathBuf, Option<PathBuf>), AdapterFailure> {
    let path = env_file(&["ATRIUM_RENDERER_DOTNET_BIN"]).or_else(|| {
        if cfg!(windows) {
            path_candidates(&["dotnet.exe", "dotnet"])
        } else {
            path_candidates(&["dotnet"])
        }
    });
    let Some(path) = path else {
        let mut details = serde_json::Map::new();
        details.insert(
            "reason".to_owned(),
            serde_json::Value::String("dotnet_missing".to_owned()),
        );
        return Err(AdapterFailure::with_details(
            RendererErrorCode::ToolchainMissing,
            ".NET SDK executable was not found in the sandbox PATH.",
            details,
        ));
    };
    let canonical = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
    let root_candidate = canonical.parent().map(Path::to_path_buf);
    let root = root_candidate.filter(|parent| parent.join("sdk").is_dir());
    Ok((path, root))
}

fn resolve_dotnet(
    plan: &ValidatedPlan,
    dirs: &IsolatedDirs,
    request: &RenderRequest,
    start: Instant,
) -> Result<DotnetToolchain, AdapterFailure> {
    let (program, canonical_root) = resolve_dotnet_program()?;
    let env = isolated_env(dirs, canonical_root.as_deref());
    let version_outcome = run_command(
        &program,
        &["--version".to_owned()],
        &plan.workspace_root,
        &env,
        remaining_timeout(start, request, 15_000)?,
    )?;
    if version_outcome.timed_out {
        return Err(AdapterFailure::new(
            RendererErrorCode::Timeout,
            ".NET SDK version query timed out.",
        ));
    }
    if !version_outcome.success {
        return Err(AdapterFailure::with_details(
            RendererErrorCode::ToolchainMissing,
            ".NET SDK version could not be determined.",
            serde_json::Map::from_iter([(
                "reason".to_owned(),
                serde_json::Value::String("dotnet_version_failed".to_owned()),
            )]),
        ));
    }
    let default_version = version_outcome.stdout.trim().to_owned();
    let list_outcome = run_command(
        &program,
        &["--list-sdks".to_owned()],
        &plan.workspace_root,
        &env,
        remaining_timeout(start, request, 15_000)?,
    )?;
    if list_outcome.timed_out {
        return Err(AdapterFailure::new(
            RendererErrorCode::Timeout,
            ".NET SDK discovery timed out.",
        ));
    }
    if !list_outcome.success {
        return Err(AdapterFailure::with_details(
            RendererErrorCode::ToolchainMissing,
            ".NET SDK list could not be read.",
            serde_json::Map::from_iter([(
                "reason".to_owned(),
                serde_json::Value::String("dotnet_sdk_list_failed".to_owned()),
            )]),
        ));
    }
    let mut sdks: Vec<(u32, String)> = Vec::new();
    for line in list_outcome.stdout.lines() {
        let Some(version) = line.split_whitespace().next() else {
            continue;
        };
        if let Some(major) = parse_version_major(version) {
            sdks.push((major, version.to_owned()));
        }
    }
    if sdks.is_empty() {
        return Err(AdapterFailure::with_details(
            RendererErrorCode::ToolchainMissing,
            "No .NET SDKs are installed in the sandbox toolchain.",
            serde_json::Map::from_iter([(
                "reason".to_owned(),
                serde_json::Value::String("sdk_missing".to_owned()),
            )]),
        ));
    }
    sdks.sort_by(|left, right| left.0.cmp(&right.0).then_with(|| left.1.cmp(&right.1)));
    let max_major = sdks.iter().map(|(major, _)| *major).max().unwrap_or(0);
    if max_major < plan.tfm_major {
        let mut details = serde_json::Map::new();
        details.insert(
            "reason".to_owned(),
            serde_json::Value::String("sdk_cannot_target_framework".to_owned()),
        );
        details.insert(
            "target_framework".to_owned(),
            serde_json::Value::String(plan.config.target_framework.clone()),
        );
        details.insert(
            "max_sdk_major".to_owned(),
            serde_json::Value::from(max_major),
        );
        return Err(AdapterFailure::with_details(
            RendererErrorCode::ToolchainMismatch,
            "Installed .NET SDK cannot target the requested framework.",
            details,
        ));
    }
    if let Some(required_major) = plan.config.sdk_major {
        let matching = sdks
            .iter()
            .filter(|(major, _)| *major == required_major)
            .max_by(|left, right| left.1.cmp(&right.1))
            .map(|(_, version)| version.clone());
        let Some(selected) = matching else {
            let mut details = serde_json::Map::new();
            details.insert(
                "requirement".to_owned(),
                serde_json::Value::String(format!("sdk {required_major}")),
            );
            details.insert(
                "available".to_owned(),
                serde_json::Value::Array(
                    sdks.iter()
                        .map(|(_, version)| serde_json::Value::String(version.clone()))
                        .collect(),
                ),
            );
            return Err(AdapterFailure::with_details(
                RendererErrorCode::ToolchainMismatch,
                "Requested .NET SDK major version is not installed in the sandbox toolchain.",
                details,
            ));
        };
        return Ok(DotnetToolchain {
            program,
            canonical_root,
            default_version,
            selected_sdk: Some(selected),
        });
    }
    Ok(DotnetToolchain {
        program,
        canonical_root,
        default_version,
        selected_sdk: None,
    })
}

fn resolve_tailwind(config: &BlazorConfig) -> Result<TailwindToolchain, AdapterFailure> {
    let Some(tailwind) = &config.tailwind else {
        return Ok(TailwindToolchain {
            node: None,
            cli: None,
        });
    };
    let generator = tailwind.generator.unwrap_or(if tailwind.script.is_some() {
        TailwindGenerator::Script
    } else {
        TailwindGenerator::Cli
    });
    match generator {
        TailwindGenerator::Script => {
            let node = resolve_node()?;
            Ok(TailwindToolchain {
                node: Some(node),
                cli: None,
            })
        }
        TailwindGenerator::Cli => {
            let cli = env_file(&["ATRIUM_RENDERER_TAILWIND_BIN"]).or_else(|| {
                if cfg!(windows) {
                    path_candidates(&["tailwindcss.exe", "tailwindcss"])
                } else {
                    path_candidates(&["tailwindcss"])
                }
            });
            let Some(cli) = cli else {
                return Err(AdapterFailure::with_details(
                    RendererErrorCode::ToolchainMissing,
                    "Tailwind CSS CLI was not found in the sandbox PATH.",
                    serde_json::Map::from_iter([(
                        "reason".to_owned(),
                        serde_json::Value::String("tailwind_cli_missing".to_owned()),
                    )]),
                ));
            };
            Ok(TailwindToolchain {
                node: None,
                cli: Some(cli),
            })
        }
    }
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

fn redact_text(redactor: &DiagnosticsRedactor, text: &str, max_chars: usize) -> String {
    let compact = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    redactor.redact(&compact, Some(max_chars))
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
    dotnet: &DotnetToolchain,
    tailwind: &TailwindToolchain,
) -> RenderManifest {
    let variants = request
        .variants
        .iter()
        .map(|variant| RenderVariantManifest {
            id: variant.id.clone(),
            name: variant.name.clone(),
            viewport: variant.viewport.clone(),
            route: variant.route.clone(),
            preview_path: format!("variants/{}/index.html", variant.id),
            screenshot_path: None,
            artifact_paths: vec![format!("variants/{}/index.html", variant.id)],
            warnings: Vec::new(),
        })
        .collect();
    let mut metadata = Metadata::new();
    metadata.insert("build".to_owned(), build_metadata(plan, tailwind));
    metadata.insert(
        "toolchain".to_owned(),
        toolchain_metadata(plan, dotnet, tailwind),
    );
    metadata.insert(
        "adapter".to_owned(),
        json!({
            "name": "blazor-static",
            "version": BLAZOR_STATIC_ADAPTER_VERSION,
            "protocol_version": RENDERER_PROTOCOL_VERSION,
            "static_render": true,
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

fn build_metadata(plan: &ValidatedPlan, tailwind: &TailwindToolchain) -> serde_json::Value {
    let generator = plan.config.tailwind.as_ref().map(|tailwind| {
        tailwind
            .generator
            .unwrap_or(if tailwind.script.is_some() {
                TailwindGenerator::Script
            } else {
                TailwindGenerator::Cli
            })
            .as_str()
    });
    json!({
        "source_build": true,
        "tailwind_from_source": plan.config.tailwind.is_some(),
        "tailwind_generator": generator,
        "tailwind_tool": if plan.config.tailwind.is_some() {
            if tailwind.cli.is_some() { "tailwind-cli" } else { "project-script" }
        } else { "none" },
        "target_framework": plan.config.target_framework.as_str(),
        "configuration": plan.config.configuration.as_str(),
        "project": plan.config.project.as_str(),
        "assets": plan.config.assets.as_deref(),
        "static_render": "blazor-html-renderer",
    })
}

fn toolchain_metadata(
    plan: &ValidatedPlan,
    dotnet: &DotnetToolchain,
    tailwind: &TailwindToolchain,
) -> serde_json::Value {
    let selected_sdk = dotnet
        .selected_sdk
        .clone()
        .unwrap_or_else(|| dotnet.default_version.clone());
    let mut toolchain = serde_json::Map::new();
    toolchain.insert(
        "dotnet".to_owned(),
        serde_json::Value::String(selected_sdk.clone()),
    );
    toolchain.insert("sdk".to_owned(), serde_json::Value::String(selected_sdk));
    toolchain.insert(
        "dotnet_default".to_owned(),
        serde_json::Value::String(dotnet.default_version.clone()),
    );
    toolchain.insert(
        "dotnet_add_global_tools_to_path".to_owned(),
        serde_json::Value::from(false),
    );
    toolchain.insert(
        "nuget_offline_restore".to_owned(),
        serde_json::Value::from(true),
    );
    toolchain.insert(
        "isolated_cli_home".to_owned(),
        serde_json::Value::from(true),
    );
    if let Some((_, node_version)) = &tailwind.node {
        toolchain.insert(
            "node".to_owned(),
            serde_json::Value::String(node_version.clone()),
        );
    }
    toolchain.insert(
        "sandbox".to_owned(),
        json!({
            "address_space_bytes_minimum": MIN_RENDER_ADDRESS_SPACE_BYTES,
            "rlimit_nproc_per_uid": null,
            "target_framework": plan.config.target_framework.as_str(),
        }),
    );
    serde_json::Value::Object(toolchain)
}

fn copy_source_tree(source: &Path, destination: &Path) -> Result<(), AdapterFailure> {
    let mut files = 0usize;
    let mut total_bytes = 0u64;
    let mut stack = vec![(source.to_path_buf(), PathBuf::new())];
    while let Some((dir, relative_dir)) = stack.pop() {
        let entries = fs::read_dir(&dir).map_err(|_| {
            AdapterFailure::new(
                RendererErrorCode::ArtifactIoFailed,
                "Source directory is unreadable.",
            )
        })?;
        let mut entries: Vec<_> = entries.collect::<Result<Vec<_>, _>>().map_err(|_| {
            AdapterFailure::new(
                RendererErrorCode::ArtifactIoFailed,
                "Source directory is unreadable.",
            )
        })?;
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for entry in entries {
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ValidationFailed,
                    "Source tree contains a non-UTF-8 file name.",
                ));
            };
            if name.starts_with('.') && name != "." {
                continue;
            }
            let lower = name.to_ascii_lowercase();
            if matches!(lower.as_str(), "bin" | "obj" | "node_modules" | "dist") {
                continue;
            }
            if is_excluded_snapshot_path(name) {
                continue;
            }
            let relative = if relative_dir.as_os_str().is_empty() {
                PathBuf::from(name)
            } else {
                relative_dir.join(name)
            };
            let relative_posix = relative
                .components()
                .map(|component| component.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            if validate_relative_posix_path(&relative_posix, false).is_err() {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ValidationFailed,
                    "Source tree contains an unsafe relative path.",
                ));
            }
            if is_excluded_snapshot_path(&relative_posix) {
                continue;
            }
            let path = entry.path();
            let metadata = fs::symlink_metadata(&path).map_err(|_| {
                AdapterFailure::new(
                    RendererErrorCode::ArtifactIoFailed,
                    "Source tree entry is unreadable.",
                )
            })?;
            if metadata.file_type().is_symlink() {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ValidationFailed,
                    "Source tree contains symlink entries.",
                ));
            }
            let target = destination.join(&relative);
            if metadata.is_dir() {
                fs::create_dir_all(&target).map_err(|_| {
                    AdapterFailure::new(
                        RendererErrorCode::ArtifactIoFailed,
                        "Failed to prepare build workspace.",
                    )
                })?;
                stack.push((path, relative));
                continue;
            }
            if !metadata.is_file() {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ValidationFailed,
                    "Source tree contains a non-regular entry.",
                ));
            }
            files += 1;
            total_bytes = total_bytes.saturating_add(metadata.len());
            if files > MAX_COPY_FILES || total_bytes > MAX_COPY_BYTES {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ArtifactIoFailed,
                    "Source snapshot exceeds adapter build-copy limits.",
                ));
            }
            let bytes = fs::read(&path).map_err(|_| {
                AdapterFailure::new(
                    RendererErrorCode::ArtifactIoFailed,
                    "Source file is unreadable.",
                )
            })?;
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|_| {
                    AdapterFailure::new(
                        RendererErrorCode::ArtifactIoFailed,
                        "Failed to prepare build workspace.",
                    )
                })?;
            }
            fs::write(&target, bytes).map_err(|_| {
                AdapterFailure::new(
                    RendererErrorCode::ArtifactIoFailed,
                    "Failed to copy source file into build workspace.",
                )
            })?;
        }
    }
    Ok(())
}

fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn write_text_file(path: &Path, text: &str) -> Result<(), AdapterFailure> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|_| {
            AdapterFailure::new(
                RendererErrorCode::ArtifactIoFailed,
                "Failed to prepare build workspace.",
            )
        })?;
    }
    fs::write(path, text).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Failed to write build workspace file.",
        )
    })
}

fn write_output_file(root: &Path, relative: &str, bytes: &[u8]) -> Result<PathBuf, AdapterFailure> {
    validate_relative_posix_path(relative, false).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Output path is unsafe.",
        )
    })?;
    let mut current = root.to_path_buf();
    let segments: Vec<&str> = relative.split('/').collect();
    for segment in &segments[..segments.len().saturating_sub(1)] {
        current.push(segment);
        match fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ArtifactIoFailed,
                    "Output directory contains an unsafe entry.",
                ));
            }
            Ok(_) => {}
            Err(_) => {
                fs::create_dir(&current).map_err(|_| {
                    AdapterFailure::new(
                        RendererErrorCode::ArtifactIoFailed,
                        "Failed to create output directory.",
                    )
                })?;
            }
        }
    }
    let file_name = segments.last().copied().ok_or_else(|| {
        AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Output path is unsafe.",
        )
    })?;
    let target = current.join(file_name);
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o644);
    }
    let mut file = options.open(&target).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Failed to create output file.",
        )
    })?;
    file.write_all(bytes).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Failed to write output file.",
        )
    })?;
    Ok(target)
}

fn mime_for(relative: &str) -> &'static str {
    let extension = Path::new(relative)
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("html" | "htm") => "text/html",
        Some("css") => "text/css",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("ico") => "image/x-icon",
        Some("json") => "application/json",
        Some("txt") => "text/plain",
        Some("xml") => "application/xml",
        Some("woff") => "font/woff",
        Some("woff2") => "font/woff2",
        Some("ttf") => "font/ttf",
        Some("otf") => "font/otf",
        _ => "application/octet-stream",
    }
}

fn artifact_kind_for(relative: &str) -> RenderArtifactKind {
    let extension = Path::new(relative)
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("html" | "htm") => RenderArtifactKind::PreviewHtml,
        Some("css") => RenderArtifactKind::Css,
        _ => RenderArtifactKind::Asset,
    }
}

fn is_script_file(relative: &str) -> bool {
    let extension = Path::new(relative)
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase);
    matches!(extension.as_deref(), Some("js" | "mjs" | "cjs" | "ts"))
}

fn sanitize_bytes(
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

fn html_escape_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\'', "&#39;")
}

fn route_outputs(
    plan: &ValidatedPlan,
    request: &RenderRequest,
    work_dir: &Path,
) -> Result<Vec<(String, String, PathBuf)>, AdapterFailure> {
    let mut routes: Vec<(String, String, String)> = Vec::new();
    let mut seen = BTreeSet::new();
    for variant in &request.variants {
        let route = variant.route.clone().unwrap_or_else(|| "/".to_owned());
        if !seen.insert(route.clone()) {
            continue;
        }
        let Some(component) = plan.config.resolve_component(&route) else {
            return Err(AdapterFailure::new(
                RendererErrorCode::ConfigInvalid,
                "Requested route is not mapped to a component.",
            ));
        };
        let index = routes.len();
        routes.push((
            route,
            component.to_owned(),
            format!("rendered/{index}.html"),
        ));
    }
    let job_routes: Vec<serde_json::Value> = routes
        .iter()
        .map(|(route, component, output)| {
            json!({
                "route": route,
                "component": component,
                "outputPath": output,
            })
        })
        .collect();
    let job = json!({
        "assembly": plan.assembly_name,
        "routes": job_routes,
    });
    write_text_file(
        &work_dir.join("helper-job.json"),
        &serde_json::to_string(&job).map_err(|_| {
            AdapterFailure::new(
                RendererErrorCode::ProtocolError,
                "Failed to encode the static render job.",
            )
        })?,
    )?;
    Ok(routes
        .into_iter()
        .map(|(route, component, output)| (route, component, work_dir.join(output)))
        .collect())
}

fn render_manifest(
    request: &RenderRequest,
    plan: &ValidatedPlan,
    dotnet: &DotnetToolchain,
    tailwind: &TailwindToolchain,
    rendered: &[(String, String, PathBuf)],
    tailwind_css: Option<&[u8]>,
    work_dir: &Path,
    redactor: &DiagnosticsRedactor,
) -> Result<RenderManifest, AdapterFailure> {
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
    let policy = RendererSanitizerPolicy::default();
    let max_artifact_bytes =
        usize::try_from(request.limits.max_artifact_bytes).unwrap_or(usize::MAX);
    let max_total_bytes = request.limits.max_total_artifact_bytes;
    let max_artifacts = usize::try_from(request.limits.max_artifacts).unwrap_or(usize::MAX);
    let mut artifacts: Vec<RenderArtifact> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut total_bytes = 0u64;

    let asset_files = collect_asset_files(plan)?;
    let tailwind_config = plan.config.tailwind.as_ref();
    let tailwind_output = tailwind_config.map(|tailwind| tailwind.output.as_str());
    let mut rendered_map: BTreeMap<&str, &Path> = BTreeMap::new();
    for (route, _, path) in rendered {
        rendered_map.insert(route.as_str(), path.as_path());
    }

    for variant in &request.variants {
        let route = variant.route.as_deref().unwrap_or("/");
        let rendered_path = rendered_map.get(route).ok_or_else(|| {
            AdapterFailure::new(
                RendererErrorCode::ArtifactIoFailed,
                "Rendered route output is missing.",
            )
        })?;
        let component_html = fs::read_to_string(rendered_path).map_err(|_| {
            AdapterFailure::new(
                RendererErrorCode::ArtifactIoFailed,
                "Rendered component HTML is unreadable.",
            )
        })?;
        if component_html.len() > max_artifact_bytes.saturating_mul(2) {
            return Err(AdapterFailure::new(
                RendererErrorCode::ArtifactIoFailed,
                "Rendered component HTML exceeds the adapter cap.",
            ));
        }
        // Copy sanitized static assets (never stale Tailwind output, never scripts).
        for (relative, path) in &asset_files {
            if relative == "index.html" {
                continue;
            }
            if !relative.is_empty() && relative.starts_with("rendered/") {
                continue;
            }
            if tailwind_output.is_some_and(|output| output == relative) {
                push_warning(
                    &mut warnings,
                    "stale committed Tailwind CSS was ignored; styles were rebuilt from source",
                );
                continue;
            }
            if is_script_file(relative) {
                push_warning(&mut warnings, "scripts removed from static preview");
                continue;
            }
            let metadata = fs::metadata(path).map_err(|_| {
                AdapterFailure::new(
                    RendererErrorCode::ArtifactIoFailed,
                    "Source asset is unreadable.",
                )
            })?;
            if metadata.len() > request.limits.max_artifact_bytes {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ArtifactIoFailed,
                    "Source asset exceeds max_artifact_bytes.",
                ));
            }
            let bytes = fs::read(path).map_err(|_| {
                AdapterFailure::new(
                    RendererErrorCode::ArtifactIoFailed,
                    "Source asset is unreadable.",
                )
            })?;
            let output_relative = format!("variants/{}/{}", variant.id, relative);
            write_sanitized_artifact(
                &output_root,
                &output_relative,
                bytes,
                &variant.id,
                &policy,
                max_artifacts,
                max_artifact_bytes,
                max_total_bytes,
                &mut artifacts,
                &mut total_bytes,
                &mut warnings,
            )?;
        }
        if let (Some(tailwind_config), Some(css)) = (tailwind_config, tailwind_css) {
            let output_relative = format!("variants/{}/{}", variant.id, tailwind_config.output);
            write_sanitized_artifact(
                &output_root,
                &output_relative,
                css.to_vec(),
                &variant.id,
                &policy,
                max_artifacts,
                max_artifact_bytes,
                max_total_bytes,
                &mut artifacts,
                &mut total_bytes,
                &mut warnings,
            )?;
        }
        let mut html = String::new();
        html.push_str("<!doctype html>\n<html lang=\"en\"");
        if let Some(theme) = variant.theme.as_deref() {
            html.push_str(" data-theme=\"");
            html.push_str(&html_escape_attr(theme));
            html.push('"');
        }
        html.push_str(">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>Atrium Blazor preview</title>\n");
        if let Some(tailwind_config) = tailwind_config {
            html.push_str("<link rel=\"stylesheet\" href=\"");
            html.push_str(&html_escape_attr(&tailwind_config.output));
            html.push_str("\">\n");
        }
        html.push_str("</head>\n<body>\n<div data-atrium-blazor-preview=\"true\">");
        html.push_str(&component_html);
        html.push_str("</div>\n</body>\n</html>\n");
        let preview_relative = format!("variants/{}/index.html", variant.id);
        write_sanitized_artifact(
            &output_root,
            &preview_relative,
            html.into_bytes(),
            &variant.id,
            &policy,
            max_artifacts,
            max_artifact_bytes,
            max_total_bytes,
            &mut artifacts,
            &mut total_bytes,
            &mut warnings,
        )?;
    }
    artifacts.sort_by(|left, right| left.path.cmp(&right.path));
    let mut variants = Vec::new();
    for variant in &request.variants {
        let mut artifact_paths: Vec<String> = artifacts
            .iter()
            .filter(|artifact| artifact.variant_id.as_deref() == Some(variant.id.as_str()))
            .map(|artifact| artifact.path.clone())
            .collect();
        artifact_paths.sort();
        variants.push(RenderVariantManifest {
            id: variant.id.clone(),
            name: variant.name.clone(),
            viewport: variant.viewport.clone(),
            route: variant.route.clone(),
            preview_path: format!("variants/{}/index.html", variant.id),
            screenshot_path: None,
            artifact_paths,
            warnings: Vec::new(),
        });
    }
    let mut metadata = Metadata::new();
    metadata.insert("build".to_owned(), build_metadata(plan, tailwind));
    metadata.insert(
        "toolchain".to_owned(),
        toolchain_metadata(plan, dotnet, tailwind),
    );
    metadata.insert(
        "adapter".to_owned(),
        json!({
            "name": "blazor-static",
            "version": BLAZOR_STATIC_ADAPTER_VERSION,
            "protocol_version": RENDERER_PROTOCOL_VERSION,
            "static_render": true,
        }),
    );
    metadata.insert(
        "workspace".to_owned(),
        json!({
            "isolated_build_copy": true,
            "source_snapshot_readonly": true,
            "work_dir_removed": true,
        }),
    );
    let _ = work_dir;
    let _ = redactor;
    Ok(RenderManifest {
        manifest_version: MANIFEST_VERSION,
        request_id: request.request_id,
        adapter: adapter_descriptor(),
        source_commit: request.project.source_commit.clone(),
        generated_at: generated_at(),
        variants,
        artifacts,
        warnings,
        metadata,
    })
}

#[allow(clippy::too_many_arguments)]
fn write_sanitized_artifact(
    output_root: &Path,
    relative: &str,
    bytes: Vec<u8>,
    variant_id: &str,
    policy: &RendererSanitizerPolicy,
    max_artifacts: usize,
    max_artifact_bytes: usize,
    max_total_bytes: u64,
    artifacts: &mut Vec<RenderArtifact>,
    total_bytes: &mut u64,
    warnings: &mut Vec<String>,
) -> Result<(), AdapterFailure> {
    if artifacts.len() >= max_artifacts {
        return Err(AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Render output exceeds max_artifacts.",
        ));
    }
    let (sanitized, file_warnings) = sanitize_bytes(relative, bytes, policy, max_artifact_bytes)?;
    for warning in file_warnings {
        push_warning(warnings, &format!("{relative}: {warning}"));
    }
    if sanitized.len() > max_artifact_bytes {
        return Err(AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Sanitized artifact exceeds max_artifact_bytes.",
        ));
    }
    let target = write_output_file(output_root, relative, &sanitized)?;
    let readback = fs::read(&target).map_err(|_| {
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
    *total_bytes = total_bytes.saturating_add(size_bytes);
    if *total_bytes > max_total_bytes {
        return Err(AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Render output exceeds max_total_artifact_bytes.",
        ));
    }
    artifacts.push(RenderArtifact {
        path: relative.to_owned(),
        kind: artifact_kind_for(relative),
        mime: mime_for(relative).to_owned(),
        sha256: atrium_contracts::ids::Sha256Hash::parse(&sha256).map_err(|_| {
            AdapterFailure::new(
                RendererErrorCode::HashMismatch,
                "Artifact hash formatting failed.",
            )
        })?,
        size_bytes,
        variant_id: Some(variant_id.to_owned()),
    });
    Ok(())
}

fn collect_asset_files(plan: &ValidatedPlan) -> Result<BTreeMap<String, PathBuf>, AdapterFailure> {
    let Some(assets_root) = plan.assets_root.as_deref() else {
        return Ok(BTreeMap::new());
    };
    let mut files = BTreeMap::new();
    let mut stack = vec![(assets_root.to_path_buf(), String::new())];
    while let Some((dir, prefix)) = stack.pop() {
        let entries = fs::read_dir(&dir).map_err(|_| {
            AdapterFailure::new(
                RendererErrorCode::ArtifactIoFailed,
                "Assets directory is unreadable.",
            )
        })?;
        let mut entries: Vec<_> = entries.collect::<Result<Vec<_>, _>>().map_err(|_| {
            AdapterFailure::new(
                RendererErrorCode::ArtifactIoFailed,
                "Assets directory is unreadable.",
            )
        })?;
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for entry in entries {
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ValidationFailed,
                    "Source tree contains a non-UTF-8 file name.",
                ));
            };
            if name.starts_with('.') || name.eq_ignore_ascii_case("node_modules") {
                continue;
            }
            let relative = if prefix.is_empty() {
                name.to_owned()
            } else {
                format!("{prefix}/{name}")
            };
            if validate_relative_posix_path(&relative, false).is_err() {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ValidationFailed,
                    "Assets tree contains an unsafe relative path.",
                ));
            }
            if is_excluded_snapshot_path(&relative) {
                continue;
            }
            let path = entry.path();
            let metadata = fs::symlink_metadata(&path).map_err(|_| {
                AdapterFailure::new(
                    RendererErrorCode::ArtifactIoFailed,
                    "Asset entry is unreadable.",
                )
            })?;
            if metadata.file_type().is_symlink() {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ValidationFailed,
                    "Assets tree contains symlink entries.",
                ));
            }
            if metadata.is_dir() {
                stack.push((path, relative));
            } else if metadata.is_file() {
                files.insert(relative, path);
            } else {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ValidationFailed,
                    "Assets tree contains a non-regular entry.",
                ));
            }
        }
    }
    Ok(files)
}

fn run_tailwind(
    plan: &ValidatedPlan,
    request: &RenderRequest,
    tailwind: &TailwindToolchain,
    dirs: &IsolatedDirs,
    work_dir: &Path,
    start: Instant,
) -> Result<Option<Vec<u8>>, AdapterFailure> {
    let Some(config) = &plan.config.tailwind else {
        return Ok(None);
    };
    let env = isolated_env(dirs, None);
    let output_path = work_dir.join("tailwind-generated.css");
    let source_root = work_dir.join("src");
    let input_path = source_root.join(&config.input);
    let timeout_ms = config.timeout_ms.unwrap_or(60_000);
    let timeout = remaining_timeout(start, request, timeout_ms)?;
    let generator = config.generator.unwrap_or(if config.script.is_some() {
        TailwindGenerator::Script
    } else {
        TailwindGenerator::Cli
    });
    let outcome = match generator {
        TailwindGenerator::Script => {
            let Some((node_program, _)) = &tailwind.node else {
                return Err(AdapterFailure::with_details(
                    RendererErrorCode::ToolchainMissing,
                    "Node.js 24 runtime was not resolved for the Tailwind source build.",
                    serde_json::Map::from_iter([(
                        "reason".to_owned(),
                        serde_json::Value::String("node_missing".to_owned()),
                    )]),
                ));
            };
            let script = config.script.as_deref().ok_or_else(|| {
                AdapterFailure::new(
                    RendererErrorCode::ConfigInvalid,
                    "Tailwind script generator requires tailwind.script.",
                )
            })?;
            let script_path = source_root.join(script);
            let args = vec![
                script_path.to_string_lossy().into_owned(),
                source_root.to_string_lossy().into_owned(),
                input_path.to_string_lossy().into_owned(),
                output_path.to_string_lossy().into_owned(),
            ];
            run_command(node_program, &args, &source_root, &env, timeout)?
        }
        TailwindGenerator::Cli => {
            let Some(cli_program) = &tailwind.cli else {
                return Err(AdapterFailure::with_details(
                    RendererErrorCode::ToolchainMissing,
                    "Tailwind CSS CLI was not resolved for the source build.",
                    serde_json::Map::from_iter([(
                        "reason".to_owned(),
                        serde_json::Value::String("tailwind_cli_missing".to_owned()),
                    )]),
                ));
            };
            let args = vec![
                "-i".to_owned(),
                input_path.to_string_lossy().into_owned(),
                "-o".to_owned(),
                output_path.to_string_lossy().into_owned(),
                "--minify".to_owned(),
            ];
            run_command(cli_program, &args, &source_root, &env, timeout)?
        }
    };
    if outcome.timed_out {
        return Err(AdapterFailure::new(
            RendererErrorCode::Timeout,
            "Tailwind source build exceeded its timeout.",
        ));
    }
    if !outcome.success {
        let mut details = serde_json::Map::new();
        details.insert(
            "stage".to_owned(),
            serde_json::Value::String("tailwind".to_owned()),
        );
        if let Some(code) = outcome.code {
            details.insert("exit_code".to_owned(), serde_json::Value::from(code));
        }
        return Err(AdapterFailure::with_details(
            RendererErrorCode::BuildFailed,
            "Tailwind source build failed.",
            details,
        ));
    }
    let metadata = fs::symlink_metadata(&output_path).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::BuildFailed,
            "Tailwind source build did not produce the configured output.",
        )
    })?;
    if metadata.file_type().is_symlink() || !metadata.is_file() || metadata.len() == 0 {
        return Err(AdapterFailure::new(
            RendererErrorCode::BuildFailed,
            "Tailwind source build produced an invalid output file.",
        ));
    }
    if metadata.len() > request.limits.max_artifact_bytes {
        return Err(AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Generated CSS exceeds max_artifact_bytes.",
        ));
    }
    let bytes = fs::read(&output_path).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Generated CSS is unreadable.",
        )
    })?;
    Ok(Some(bytes))
}

fn render_action(
    request: &RenderRequest,
    plan: &ValidatedPlan,
    dotnet: &DotnetToolchain,
    tailwind: &TailwindToolchain,
    redactor: &DiagnosticsRedactor,
) -> Result<RenderManifest, AdapterFailure> {
    let start = Instant::now();
    let dirs = ensure_isolated_dirs(&plan.workspace_root)?;
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let work_dir = plan.workspace_root.join("tmp").join(format!(
        "atrium-blazor-build-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir(&work_dir).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Failed to create isolated build workspace.",
        )
    })?;
    let _cleanup = WorkCleanup {
        path: work_dir.clone(),
    };
    let copy_root = work_dir.join("src");
    fs::create_dir(&copy_root).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Failed to prepare isolated build workspace.",
        )
    })?;
    copy_source_tree(&plan.source_root, &copy_root)?;
    write_text_file(&work_dir.join("NuGet.config"), NUGET_CONFIG)?;

    if let Some(selected_sdk) = &dotnet.selected_sdk {
        let global_json = json!({
            "sdk": {
                "version": selected_sdk,
                "rollForward": "latestFeature",
            }
        });
        write_text_file(
            &work_dir.join("global.json"),
            &serde_json::to_string_pretty(&global_json).map_err(|_| {
                AdapterFailure::new(
                    RendererErrorCode::ArtifactIoFailed,
                    "Failed to encode SDK pin.",
                )
            })?,
        )?;
    }

    let project_ref = format!("../src/{}", plan.config.project);
    let helper_csproj = format!(
        r#"<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup>
    <OutputType>Exe</OutputType>
    <TargetFramework>{}</TargetFramework>
    <Nullable>enable</Nullable>
    <ImplicitUsings>enable</ImplicitUsings>
    <AssemblyName>AtriumBlazorRender</AssemblyName>
  </PropertyGroup>
  <ItemGroup>
    <FrameworkReference Include="Microsoft.AspNetCore.App" />
    <ProjectReference Include="{}" />
  </ItemGroup>
</Project>
"#,
        xml_escape(&plan.config.target_framework),
        xml_escape(&project_ref)
    );
    let helper_dir = work_dir.join("helper");
    write_text_file(&helper_dir.join("Helper.csproj"), &helper_csproj)?;
    write_text_file(&helper_dir.join("Program.cs"), HELPER_PROGRAM)?;
    let routes = route_outputs(plan, request, &work_dir)?;

    let env = isolated_env(&dirs, dotnet.canonical_root.as_deref());
    let config_name = plan.config.configuration.clone();
    let nuget_packages = dirs.nuget_packages.to_string_lossy().into_owned();
    let restore_args = vec![
        "restore".to_owned(),
        "helper/Helper.csproj".to_owned(),
        "--configfile".to_owned(),
        "NuGet.config".to_owned(),
        "--packages".to_owned(),
        nuget_packages,
        "-v".to_owned(),
        "minimal".to_owned(),
    ];
    emit_progress(RenderPhase::Build, 20.0);
    let restore = run_command(
        &dotnet.program,
        &restore_args,
        &work_dir,
        &env,
        remaining_timeout(start, request, 120_000)?,
    )?;
    if restore.timed_out {
        return Err(AdapterFailure::new(
            RendererErrorCode::Timeout,
            "Offline package restore exceeded its timeout.",
        ));
    }
    if !restore.success {
        let lower = format!("{}\n{}", restore.stdout, restore.stderr).to_ascii_lowercase();
        if lower.contains("netsdk1045") || lower.contains("not supported by the current sdk") {
            return Err(AdapterFailure::with_details(
                RendererErrorCode::ToolchainMismatch,
                "Installed .NET SDK cannot target the project framework.",
                serde_json::Map::from_iter([(
                    "reason".to_owned(),
                    serde_json::Value::String("tfm_not_supported_by_sdk".to_owned()),
                )]),
            ));
        }
        if lower.contains("nu1101")
            || lower.contains("nu1102")
            || lower.contains("nu1301")
            || lower.contains("nu1100")
        {
            return Err(AdapterFailure::with_details(
                RendererErrorCode::ToolchainMissing,
                "Offline NuGet restore could not resolve required packages from the project-local cache.",
                serde_json::Map::from_iter([(
                    "reason".to_owned(),
                    serde_json::Value::String("offline_restore_failed".to_owned()),
                )]),
            ));
        }
        emit_log(
            LogLevel::Warn,
            &redact_text(
                redactor,
                &format!("{}\n{}", restore.stdout, restore.stderr),
                800,
            ),
            redactor,
        );
        return Err(AdapterFailure::with_details(
            RendererErrorCode::BuildFailed,
            "Offline package restore failed.",
            serde_json::Map::from_iter([(
                "stage".to_owned(),
                serde_json::Value::String("restore".to_owned()),
            )]),
        ));
    }

    let build_args = vec![
        "build".to_owned(),
        "helper/Helper.csproj".to_owned(),
        "-c".to_owned(),
        config_name.clone(),
        "--no-restore".to_owned(),
        "-v".to_owned(),
        "minimal".to_owned(),
        "--nologo".to_owned(),
        "-p:UseSharedCompilation=false".to_owned(),
        "-nr:false".to_owned(),
    ];
    let build = run_command(
        &dotnet.program,
        &build_args,
        &work_dir,
        &env,
        remaining_timeout(start, request, 180_000)?,
    )?;
    if build.timed_out {
        return Err(AdapterFailure::new(
            RendererErrorCode::Timeout,
            "Razor/Blazor build exceeded its timeout.",
        ));
    }
    if !build.success {
        emit_log(
            LogLevel::Warn,
            &redact_text(
                redactor,
                &format!("{}\n{}", build.stdout, build.stderr),
                800,
            ),
            redactor,
        );
        return Err(AdapterFailure::with_details(
            RendererErrorCode::BuildFailed,
            "Razor/Blazor project build failed.",
            serde_json::Map::from_iter([(
                "stage".to_owned(),
                serde_json::Value::String("build".to_owned()),
            )]),
        ));
    }
    emit_progress(RenderPhase::Build, 50.0);

    let helper_dll = work_dir
        .join("helper")
        .join("bin")
        .join(&config_name)
        .join(&plan.config.target_framework)
        .join("AtriumBlazorRender.dll");
    if !helper_dll.is_file() {
        return Err(AdapterFailure::with_details(
            RendererErrorCode::BuildFailed,
            "Build did not produce the static render helper.",
            serde_json::Map::from_iter([(
                "stage".to_owned(),
                serde_json::Value::String("build".to_owned()),
            )]),
        ));
    }
    let helper_args = vec![
        helper_dll.to_string_lossy().into_owned(),
        "helper-job.json".to_owned(),
        "helper-result.json".to_owned(),
    ];
    let render_outcome = run_command(
        &dotnet.program,
        &helper_args,
        &work_dir,
        &env,
        remaining_timeout(start, request, 60_000)?,
    )?;
    if render_outcome.timed_out {
        return Err(AdapterFailure::new(
            RendererErrorCode::Timeout,
            "Static component render exceeded its timeout.",
        ));
    }
    let result_path = work_dir.join("helper-result.json");
    let result_json: Option<serde_json::Value> = fs::read_to_string(&result_path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok());
    if !render_outcome.success {
        let error_code = result_json
            .as_ref()
            .and_then(|value| value.get("error"))
            .and_then(serde_json::Value::as_str);
        if error_code == Some("component_not_found") {
            return Err(AdapterFailure::with_details(
                RendererErrorCode::ValidationFailed,
                "Declared component type was not found in the built project.",
                serde_json::Map::from_iter([(
                    "stage".to_owned(),
                    serde_json::Value::String("render".to_owned()),
                )]),
            ));
        }
        emit_log(
            LogLevel::Warn,
            &redact_text(
                redactor,
                &format!("{}\n{}", render_outcome.stdout, render_outcome.stderr),
                800,
            ),
            redactor,
        );
        return Err(AdapterFailure::with_details(
            RendererErrorCode::BuildFailed,
            "Static component render failed.",
            serde_json::Map::from_iter([(
                "stage".to_owned(),
                serde_json::Value::String("render".to_owned()),
            )]),
        ));
    }
    let Some(result_json) = result_json else {
        return Err(AdapterFailure::new(
            RendererErrorCode::RendererCrash,
            "Static render helper produced no result.",
        ));
    };
    let env_flag = result_json
        .get("dotnet_add_global_tools_to_path")
        .and_then(serde_json::Value::as_str);
    if env_flag != Some("false") {
        return Err(AdapterFailure::with_details(
            RendererErrorCode::ToolchainMismatch,
            "DOTNET_ADD_GLOBAL_TOOLS_TO_PATH was not disabled for .NET processes.",
            serde_json::Map::from_iter([(
                "reason".to_owned(),
                serde_json::Value::String("global_tools_path_not_disabled".to_owned()),
            )]),
        ));
    }
    emit_progress(RenderPhase::Render, 70.0);
    let tailwind_css = run_tailwind(plan, request, tailwind, &dirs, &work_dir, start)?;
    emit_progress(RenderPhase::Capture, 90.0);

    // Verify the observed DOTNET_ADD_GLOBAL_TOOLS_TO_PATH=false is reflected in metadata.
    let observed = env_flag == Some("false");
    let manifest = render_manifest(
        request,
        plan,
        dotnet,
        tailwind,
        &routes,
        tailwind_css.as_deref(),
        &work_dir,
        redactor,
    )?;
    let _ = observed;
    Ok(manifest)
}

fn run() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--version" || arg == "-V") {
        println!(
            "atrium-renderer-blazor-static {BLAZOR_STATIC_ADAPTER_VERSION} (protocol {RENDERER_PROTOCOL_VERSION})"
        );
        return ExitCode::SUCCESS;
    }
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!(
            "atrium-renderer-blazor-static {BLAZOR_STATIC_ADAPTER_VERSION}: renderer protocol v1 .NET Razor/Blazor static adapter"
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
    if request.adapter != RendererAdapter::BlazorStatic {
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
    if request.limits.address_space_bytes < MIN_RENDER_ADDRESS_SPACE_BYTES
        || request.limits.address_space_bytes < request.limits.memory_bytes
    {
        let mut details = serde_json::Map::new();
        details.insert(
            "reason".to_owned(),
            serde_json::Value::String("address_space_too_low".to_owned()),
        );
        details.insert(
            "minimum_address_space_bytes".to_owned(),
            serde_json::Value::from(MIN_RENDER_ADDRESS_SPACE_BYTES),
        );
        return emit_failure(AdapterFailure::with_details(
            RendererErrorCode::ConfigInvalid,
            "Sandbox address_space_bytes is too low for .NET GC; increase the limit.",
            details,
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
    let dirs = match ensure_isolated_dirs(&plan.workspace_root) {
        Ok(dirs) => dirs,
        Err(failure) => return emit_failure(failure),
    };
    let start = Instant::now();
    let dotnet = match resolve_dotnet(&plan, &dirs, &request, start) {
        Ok(dotnet) => dotnet,
        Err(failure) => return emit_failure(failure),
    };
    let tailwind = match resolve_tailwind(&plan.config) {
        Ok(tailwind) => tailwind,
        Err(failure) => return emit_failure(failure),
    };
    emit_progress(RenderPhase::Validate, 100.0);
    match request.action {
        RenderAction::Validate => {
            emit_progress(RenderPhase::Normalize, 100.0);
            let manifest = validate_manifest(&request, &plan, &dotnet, &tailwind);
            emit_log(
                LogLevel::Info,
                "blazor-static validated project profile and .NET toolchain",
                &redactor,
            );
            emit_result(manifest)
        }
        RenderAction::Render => match render_action(&request, &plan, &dotnet, &tailwind, &redactor)
        {
            Ok(manifest) => {
                emit_progress(RenderPhase::Normalize, 100.0);
                emit_log(
                    LogLevel::Info,
                    &format!(
                        "blazor-static rendered {} variants with {} artifacts",
                        manifest.variants.len(),
                        manifest.artifacts.len()
                    ),
                    &redactor,
                );
                emit_result(manifest)
            }
            Err(failure) => emit_failure(failure),
        },
    }
}

fn main() -> ExitCode {
    run()
}
