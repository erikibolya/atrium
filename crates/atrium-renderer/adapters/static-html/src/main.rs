//! First-party `static-html` renderer adapter executable implementing protocol v1 (P4-03).
//!
//! Reads one `RenderRequest` JSON line from stdin, validates strict `adapter_config`
//! (`entry`, `styles`, optional `base_path`, optional `tailwind_from_source`), verifies the
//! source snapshot and emits NDJSON `progress`/`log` messages plus exactly one terminal `result`
//! manifest or `error`. On `render` it packages each requested variant under
//! `variants/<id>/...`, sanitizes HTML/CSS/SVG with the shared P4-02 sanitizer, computes honest
//! sha256/size fields, never copies scripts/secret files and never serves/fetches remote URLs.
//!
//! Source-built Tailwind/style configurations are rejected with an actionable `config_invalid`
//! task error recommending a source-building adapter instead of silently copying committed CSS.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use atrium_contracts::common::Metadata;
use atrium_contracts::renderer::{
    AdapterDescriptor, AdapterMessage, LogLevel, MANIFEST_VERSION, RENDERER_PROTOCOL_VERSION,
    RenderAction, RenderArtifact, RenderArtifactKind, RenderManifest, RenderPhase, RenderRequest,
    RenderVariantManifest, RendererAdapter, RendererError, RendererErrorCode,
    RendererSanitizerPolicy,
};
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::Validate as _;
use atrium_core::renderer::{
    ArtifactDigestExpectation, is_excluded_snapshot_path, sha256_wire,
    validate_relative_posix_path, verify_artifact_bytes,
};
use atrium_renderer::redact::DiagnosticsRedactor;
use atrium_renderer::registry::STATIC_HTML_ADAPTER_VERSION;
use atrium_renderer::sanitize::{is_safe_local_url, sanitize_css, sanitize_html, sanitize_svg};
use serde::Deserialize;
use serde_json::json;

const MAX_REQUEST_LINE_BYTES: usize = 512 * 1024;
const MAX_WARNINGS: usize = 100;
const MAX_WARNING_CHARS: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum StylesMode {
    #[default]
    Built,
    None,
    Source,
    Tailwind,
}

impl StylesMode {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Built => "built",
            Self::None => "none",
            Self::Source => "source",
            Self::Tailwind => "tailwind",
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StaticHtmlConfig {
    #[serde(default = "default_entry")]
    entry: String,
    #[serde(default)]
    styles: StylesMode,
    #[serde(default)]
    base_path: Option<String>,
    #[serde(default)]
    tailwind_from_source: bool,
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

struct ValidatedSource {
    entry_relative: String,
    files: BTreeMap<String, PathBuf>,
    warnings: Vec<String>,
    config: StaticHtmlConfig,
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

fn emit_log(level: LogLevel, message: &str) {
    let redactor = DiagnosticsRedactor::new(Vec::new(), Vec::new(), MAX_WARNING_CHARS);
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
        name: RendererAdapter::StaticHtml,
        version: STATIC_HTML_ADAPTER_VERSION.to_owned(),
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

fn parse_config(request: &RenderRequest) -> Result<StaticHtmlConfig, AdapterFailure> {
    let value = serde_json::Value::Object(request.adapter_config.clone());
    let config: StaticHtmlConfig = serde_json::from_value(value).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ConfigInvalid,
            "static-html adapter_config is invalid or contains unknown fields.",
        )
    })?;
    if validate_relative_posix_path(&config.entry, false).is_err() {
        return Err(AdapterFailure::new(
            RendererErrorCode::ConfigInvalid,
            "static-html config entry must be a safe relative POSIX path.",
        ));
    }
    if let Some(base_path) = config.base_path.as_deref()
        && validate_relative_posix_path(base_path, true).is_err()
    {
        return Err(AdapterFailure::new(
            RendererErrorCode::ConfigInvalid,
            "static-html config base_path must be a safe relative POSIX path.",
        ));
    }
    if matches!(config.styles, StylesMode::Source | StylesMode::Tailwind)
        || config.tailwind_from_source
    {
        let mut details = serde_json::Map::new();
        details.insert(
            "reason".to_owned(),
            serde_json::Value::String("source_build_required".to_owned()),
        );
        details.insert(
            "suggested_adapters".to_owned(),
            json!(["playwright-web", "blazor-static"]),
        );
        details.insert(
            "styles".to_owned(),
            serde_json::Value::String(config.styles.as_str().to_owned()),
        );
        return Err(AdapterFailure::with_details(
            RendererErrorCode::ConfigInvalid,
            "static-html does not build Tailwind/styles from source; prebuild styles into static assets or use a source-building adapter.",
            details,
        ));
    }
    Ok(config)
}

fn safe_join_existing_root(
    root: &Path,
    relative: &str,
    allow_current: bool,
) -> Result<PathBuf, AdapterFailure> {
    validate_relative_posix_path(relative, allow_current).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ConfigInvalid,
            "Path must be a safe relative POSIX path.",
        )
    })?;
    if allow_current && relative == "." {
        return Ok(root.to_path_buf());
    }
    let mut current = root.to_path_buf();
    for segment in relative.split('/') {
        current.push(segment);
    }
    Ok(current)
}

fn container_dir(relative: &str) -> PathBuf {
    let current = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    current.join(relative)
}

fn validate_source(
    request: &RenderRequest,
    config: StaticHtmlConfig,
) -> Result<ValidatedSource, AdapterFailure> {
    let source_snapshot_root = container_dir("source");
    let canonical_snapshot_root = fs::canonicalize(&source_snapshot_root).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Source snapshot directory is unavailable.",
        )
    })?;
    if !canonical_snapshot_root.is_dir() {
        return Err(AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Source snapshot directory is unavailable.",
        ));
    }
    let source_root =
        safe_join_existing_root(&canonical_snapshot_root, &request.project.source_dir, true)?;
    let source_meta = fs::symlink_metadata(&source_root).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ValidationFailed,
            "Declared source directory is missing from the snapshot.",
        )
    })?;
    if source_meta.file_type().is_symlink() || !source_meta.is_dir() {
        return Err(AdapterFailure::new(
            RendererErrorCode::ValidationFailed,
            "Declared source directory is not a regular directory.",
        ));
    }
    let canonical_source_root = fs::canonicalize(&source_root).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Source directory is unreadable.",
        )
    })?;
    if !canonical_source_root.starts_with(&canonical_snapshot_root) {
        return Err(AdapterFailure::new(
            RendererErrorCode::ValidationFailed,
            "Source directory escapes the source snapshot.",
        ));
    }

    let entry_path = resolve_contained_file(&canonical_source_root, &config.entry)
        .map_err(|reason| AdapterFailure::new(RendererErrorCode::ValidationFailed, reason))?;
    let mut files = BTreeMap::new();
    let mut warnings = Vec::new();
    scan_source_tree(
        &canonical_source_root,
        &canonical_source_root,
        &mut files,
        &mut warnings,
        request,
    )?;
    let _ = entry_path;
    if !files.contains_key(&config.entry) {
        return Err(AdapterFailure::new(
            RendererErrorCode::ValidationFailed,
            "Configured entry file is missing from the source tree.",
        ));
    }
    verify_local_assets(&canonical_source_root, &config.entry)?;

    Ok(ValidatedSource {
        entry_relative: config.entry.clone(),
        files,
        warnings,
        config,
    })
}

fn resolve_contained_file(root: &Path, relative: &str) -> Result<PathBuf, &'static str> {
    validate_relative_posix_path(relative, false)
        .map_err(|_| "Entry path must be a safe relative POSIX path.")?;
    let mut current = root.to_path_buf();
    for segment in relative.split('/') {
        current.push(segment);
        let metadata = fs::symlink_metadata(&current)
            .map_err(|_| "Configured entry file is missing from the source tree.")?;
        if metadata.file_type().is_symlink() {
            return Err("Source tree contains symlink entries.");
        }
    }
    let metadata = fs::symlink_metadata(&current)
        .map_err(|_| "Configured entry file is missing from the source tree.")?;
    if !metadata.is_file() {
        return Err("Configured entry path is not a regular file.");
    }
    let canonical =
        fs::canonicalize(&current).map_err(|_| "Configured entry file is unreadable.")?;
    if !canonical.starts_with(root) {
        return Err("Source entry escapes the source tree.");
    }
    Ok(canonical)
}

fn scan_source_tree(
    root: &Path,
    dir: &Path,
    files: &mut BTreeMap<String, PathBuf>,
    warnings: &mut Vec<String>,
    request: &RenderRequest,
) -> Result<(), AdapterFailure> {
    let max_scan = usize::try_from(request.limits.max_artifacts)
        .unwrap_or(usize::MAX)
        .saturating_mul(request.variants.len().max(1))
        .clamp(64, 20_000);
    let entries = fs::read_dir(dir).map_err(|_| {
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
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let relative = path
            .strip_prefix(root)
            .ok()
            .and_then(|rel| {
                rel.components()
                    .map(|c| c.as_os_str().to_str())
                    .collect::<Option<Vec<_>>>()
            })
            .map(|components| components.join("/"))
            .ok_or_else(|| {
                AdapterFailure::new(
                    RendererErrorCode::ValidationFailed,
                    "Source tree contains an unsupported path.",
                )
            })?;
        if validate_relative_posix_path(&relative, false).is_err() {
            return Err(AdapterFailure::new(
                RendererErrorCode::ValidationFailed,
                "Source tree contains an unsafe relative path.",
            ));
        }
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
        if metadata.is_dir() {
            if name.eq_ignore_ascii_case(".git") || is_excluded_snapshot_path(&relative) {
                continue;
            }
            scan_source_tree(root, &path, files, warnings, request)?;
            continue;
        }
        if !metadata.is_file() {
            return Err(AdapterFailure::new(
                RendererErrorCode::ValidationFailed,
                "Source tree contains a non-regular file.",
            ));
        }
        if is_excluded_snapshot_path(&relative) {
            continue;
        }
        if is_script_extension(&relative) {
            push_warning(warnings, "scripts removed from static preview");
            continue;
        }
        if files.len() >= max_scan {
            return Err(AdapterFailure::new(
                RendererErrorCode::ValidationFailed,
                "Source tree contains too many files for the configured artifact limits.",
            ));
        }
        files.insert(relative, path);
    }
    Ok(())
}

fn file_extension(relative: &str) -> Option<String> {
    Path::new(relative)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
}

fn is_script_extension(relative: &str) -> bool {
    matches!(
        file_extension(relative).as_deref(),
        Some("js" | "mjs" | "cjs" | "ts")
    )
}

fn push_warning(warnings: &mut Vec<String>, warning: &str) {
    let bounded = warning.chars().take(MAX_WARNING_CHARS).collect::<String>();
    if warnings.len() < MAX_WARNINGS && !warnings.contains(&bounded) {
        warnings.push(bounded);
    }
}

fn verify_local_assets(source_root: &Path, entry: &str) -> Result<(), AdapterFailure> {
    let entry_path = source_root.join(entry);
    let metadata = fs::metadata(&entry_path).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ValidationFailed,
            "Configured entry file is unreadable.",
        )
    })?;
    if metadata.len() > 4 * 1024 * 1024 {
        return Err(AdapterFailure::new(
            RendererErrorCode::ValidationFailed,
            "Entry HTML exceeds the static adapter validation cap.",
        ));
    }
    let html = fs::read_to_string(&entry_path).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ValidationFailed,
            "Entry HTML is not readable UTF-8 text.",
        )
    })?;
    let parent = Path::new(entry).parent().map_or_else(String::new, |path| {
        path.to_string_lossy().replace('\\', "/")
    });
    let mut missing = Vec::new();
    for reference in extract_local_references(&html) {
        let Some(resolved) = resolve_reference(&parent, &reference) else {
            continue;
        };
        let target = source_root.join(&resolved);
        let metadata = fs::symlink_metadata(&target);
        let ok =
            metadata.is_ok_and(|metadata| metadata.is_file() && !metadata.file_type().is_symlink());
        if !ok && missing.len() < 20 && !missing.contains(&reference) {
            missing.push(reference);
        }
    }
    if !missing.is_empty() {
        let mut details = serde_json::Map::new();
        details.insert("missing_assets".to_owned(), json!(missing));
        return Err(AdapterFailure::with_details(
            RendererErrorCode::ValidationFailed,
            "Referenced local assets are missing from the source tree.",
            details,
        ));
    }
    Ok(())
}

fn extract_local_references(html: &str) -> Vec<String> {
    let mut references = Vec::new();
    let lower = html.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut index = 0usize;
    while index + 5 < bytes.len() {
        let attr = if lower[index..].starts_with("src=") {
            Some("src=")
        } else if lower[index..].starts_with("href=") {
            Some("href=")
        } else {
            None
        };
        let Some(attr) = attr else {
            index += 1;
            continue;
        };
        let before = bytes.get(index.wrapping_sub(1)).copied();
        if before.is_some_and(|byte| byte.is_ascii_alphanumeric() || byte == b'-') {
            index += attr.len();
            continue;
        }
        let mut cursor = index + attr.len();
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor >= bytes.len() {
            break;
        }
        let quote = bytes[cursor];
        if quote != b'"' && quote != b'\'' {
            index = cursor;
            continue;
        }
        cursor += 1;
        let start = cursor;
        while cursor < bytes.len() && bytes[cursor] != quote {
            cursor += 1;
        }
        if cursor <= html.len() {
            let raw = &html[start.min(html.len())..cursor.min(html.len())];
            let trimmed = raw.trim();
            if !trimmed.is_empty()
                && !trimmed.starts_with('#')
                && !trimmed.starts_with('/')
                && is_safe_local_url(trimmed, true)
            {
                references.push(
                    trimmed
                        .split(['?', '#'])
                        .next()
                        .unwrap_or(trimmed)
                        .to_owned(),
                );
            }
        }
        index = cursor + 1;
    }
    references
}

fn resolve_reference(parent: &str, reference: &str) -> Option<String> {
    let mut parts: Vec<&str> = if parent.is_empty() {
        Vec::new()
    } else {
        parent.split('/').collect()
    };
    for segment in reference.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

fn sanitize_bytes(
    relative: &str,
    bytes: Vec<u8>,
    policy: &RendererSanitizerPolicy,
    max_bytes: usize,
) -> Result<(Vec<u8>, Vec<String>), AdapterFailure> {
    let kind = match file_extension(relative).as_deref() {
        Some("html" | "htm") => Some("html"),
        Some("css") => Some("css"),
        Some("svg") => Some("svg"),
        _ => None,
    };
    let Some(kind) = kind else {
        return Ok((bytes, Vec::new()));
    };
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > policy.max_input_bytes {
        return Err(AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Source preview file exceeds the sanitizer input cap.",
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

fn mime_for(relative: &str) -> &'static str {
    match file_extension(relative).as_deref() {
        Some("html" | "htm") => "text/html",
        Some("css") => "text/css",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("ico") => "image/x-icon",
        Some("json") => "application/json",
        Some("txt" | "md" | "markdown") => "text/plain",
        Some("xml") => "application/xml",
        Some("woff") => "font/woff",
        Some("woff2") => "font/woff2",
        Some("ttf") => "font/ttf",
        Some("otf") => "font/otf",
        _ => "application/octet-stream",
    }
}

fn artifact_kind_for(relative: &str) -> RenderArtifactKind {
    match file_extension(relative).as_deref() {
        Some("html" | "htm") => RenderArtifactKind::PreviewHtml,
        Some("css") => RenderArtifactKind::Css,
        _ => RenderArtifactKind::Asset,
    }
}

fn create_dir_contained(root: &Path, relative: &str) -> Result<PathBuf, AdapterFailure> {
    let mut current = root.to_path_buf();
    for segment in relative.split('/') {
        current.push(segment);
        match fs::symlink_metadata(&current) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() || !metadata.is_dir() {
                    return Err(AdapterFailure::new(
                        RendererErrorCode::ArtifactIoFailed,
                        "Output directory contains an unsafe entry.",
                    ));
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                fs::create_dir(&current).map_err(|_| {
                    AdapterFailure::new(
                        RendererErrorCode::ArtifactIoFailed,
                        "Failed to create output directory.",
                    )
                })?;
            }
            Err(_) => {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ArtifactIoFailed,
                    "Output directory is unreadable.",
                ));
            }
        }
    }
    Ok(current)
}

fn write_new_contained(
    output_root: &Path,
    relative: &str,
    bytes: &[u8],
) -> Result<PathBuf, AdapterFailure> {
    validate_relative_posix_path(relative, false).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Output path is unsafe.",
        )
    })?;
    let (dir_relative, file_name) = match relative.rsplit_once('/') {
        Some((dir, name)) => (dir, name),
        None => ("", relative),
    };
    let dir = if dir_relative.is_empty() {
        output_root.to_path_buf()
    } else {
        create_dir_contained(output_root, dir_relative)?
    };
    let target = dir.join(file_name);
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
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

fn validate_action(
    request: &RenderRequest,
    source: &ValidatedSource,
) -> Result<RenderManifest, AdapterFailure> {
    let policy = RendererSanitizerPolicy::default();
    let mut warnings = source.warnings.clone();
    for (relative, path) in &source.files {
        if matches!(
            file_extension(relative).as_deref(),
            Some("html" | "htm" | "css" | "svg")
        ) {
            let metadata = fs::metadata(path).map_err(|_| {
                AdapterFailure::new(
                    RendererErrorCode::ArtifactIoFailed,
                    "Source file is unreadable.",
                )
            })?;
            if metadata.len() > policy.max_input_bytes {
                continue;
            }
            let bytes = fs::read(path).map_err(|_| {
                AdapterFailure::new(
                    RendererErrorCode::ArtifactIoFailed,
                    "Source file is unreadable.",
                )
            })?;
            let max_output = usize::try_from(policy.max_output_bytes)
                .unwrap_or(usize::MAX)
                .min(4 * 1024 * 1024);
            let (_, file_warnings) = sanitize_bytes(relative, bytes, &policy, max_output)?;
            for warning in file_warnings {
                push_warning(&mut warnings, &format!("{relative}: {warning}"));
            }
        }
    }
    let variants = request
        .variants
        .iter()
        .map(|variant| RenderVariantManifest {
            id: variant.id.clone(),
            name: variant.name.clone(),
            viewport: variant.viewport.clone(),
            route: variant.route.clone(),
            preview_path: format!("variants/{}/{}", variant.id, source.entry_relative),
            screenshot_path: None,
            artifact_paths: vec![format!("variants/{}/{}", variant.id, source.entry_relative)],
            warnings: Vec::new(),
        })
        .collect::<Vec<_>>();
    let mut metadata = Metadata::new();
    metadata.insert(
        "build".to_owned(),
        json!({
            "tailwind_from_source": false,
            "styles": source.config.styles.as_str(),
            "entry": source.entry_relative,
            "base_path": source.config.base_path,
        }),
    );
    Ok(RenderManifest {
        manifest_version: MANIFEST_VERSION,
        request_id: request.request_id,
        adapter: adapter_descriptor(),
        source_commit: request.project.source_commit.clone(),
        generated_at: generated_at(),
        variants,
        artifacts: Vec::new(),
        warnings: warnings.into_iter().take(MAX_WARNINGS).collect(),
        metadata,
    })
}

#[allow(clippy::too_many_lines)]
fn render_action(
    request: &RenderRequest,
    source: &ValidatedSource,
) -> Result<RenderManifest, AdapterFailure> {
    if request.variants.is_empty() {
        return Err(AdapterFailure::new(
            RendererErrorCode::ConfigInvalid,
            "At least one variant is required.",
        ));
    }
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
    if validate_relative_posix_path(&request.output_dir, false).is_err() {
        return Err(AdapterFailure::new(
            RendererErrorCode::ConfigInvalid,
            "output_dir must be a safe relative POSIX path.",
        ));
    }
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
    let output_root = fs::canonicalize(&output_candidate).map_err(|_| {
        AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Output directory is unavailable.",
        )
    })?;
    if !output_root.starts_with(&canonical_cwd) {
        return Err(AdapterFailure::new(
            RendererErrorCode::ArtifactIoFailed,
            "Output directory escapes the render workspace.",
        ));
    }
    create_dir_contained(&output_root, "variants")?;

    let policy = RendererSanitizerPolicy::default();
    let max_artifact_bytes =
        usize::try_from(request.limits.max_artifact_bytes).unwrap_or(usize::MAX);
    let max_total_bytes = request.limits.max_total_artifact_bytes;
    let max_artifacts = usize::try_from(request.limits.max_artifacts).unwrap_or(usize::MAX);
    let mut artifacts: Vec<RenderArtifact> = Vec::new();
    let mut variant_manifests: Vec<RenderVariantManifest> = Vec::new();
    let mut top_warnings: Vec<String> = source.warnings.clone();
    let mut total_bytes: u64 = 0;
    let mut seen_variant_ids = BTreeSet::new();

    for variant in &request.variants {
        if !seen_variant_ids.insert(variant.id.clone()) {
            return Err(AdapterFailure::new(
                RendererErrorCode::ConfigInvalid,
                "Variant ids must be unique.",
            ));
        }
        let variant_dir_relative = format!("variants/{}", variant.id);
        create_dir_contained(&output_root, &variant_dir_relative)?;
        let mut variant_paths = Vec::new();
        let mut variant_warnings = Vec::new();
        for (relative, source_path) in &source.files {
            if artifacts.len() >= max_artifacts {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ArtifactIoFailed,
                    "Render output exceeds max_artifacts.",
                ));
            }
            let metadata = fs::metadata(source_path).map_err(|_| {
                AdapterFailure::new(
                    RendererErrorCode::ArtifactIoFailed,
                    "Source file is unreadable.",
                )
            })?;
            if metadata.len() > u64::try_from(max_artifact_bytes).unwrap_or(u64::MAX) {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ArtifactIoFailed,
                    "Source file exceeds max_artifact_bytes.",
                ));
            }
            let raw = fs::read(source_path).map_err(|_| {
                AdapterFailure::new(
                    RendererErrorCode::ArtifactIoFailed,
                    "Source file is unreadable.",
                )
            })?;
            let (bytes, warnings) = sanitize_bytes(relative, raw, &policy, max_artifact_bytes)?;
            for warning in warnings {
                let message = format!("{relative}: {warning}");
                push_warning(&mut variant_warnings, &message);
                push_warning(&mut top_warnings, &message);
            }
            let size_bytes = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
            if size_bytes > request.limits.max_artifact_bytes {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ArtifactIoFailed,
                    "Sanitized artifact exceeds max_artifact_bytes.",
                ));
            }
            total_bytes = total_bytes.saturating_add(size_bytes);
            if total_bytes > max_total_bytes {
                return Err(AdapterFailure::new(
                    RendererErrorCode::ArtifactIoFailed,
                    "Render output exceeds max_total_artifact_bytes.",
                ));
            }
            let output_relative = format!("variants/{}/{}", variant.id, relative);
            let target = write_new_contained(&output_root, &output_relative, &bytes)?;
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
            let artifact = RenderArtifact {
                path: output_relative.clone(),
                kind: artifact_kind_for(relative),
                mime: mime_for(relative).to_owned(),
                sha256: atrium_contracts::ids::Sha256Hash::parse(&sha256).map_err(|_| {
                    AdapterFailure::new(
                        RendererErrorCode::HashMismatch,
                        "Artifact hash formatting failed.",
                    )
                })?,
                size_bytes: u64::try_from(readback.len()).unwrap_or(u64::MAX),
                variant_id: Some(variant.id.clone()),
            };
            variant_paths.push(output_relative);
            artifacts.push(artifact);
        }
        variant_paths.sort();
        variant_manifests.push(RenderVariantManifest {
            id: variant.id.clone(),
            name: variant.name.clone(),
            viewport: variant.viewport.clone(),
            route: variant.route.clone(),
            preview_path: format!("variants/{}/{}", variant.id, source.entry_relative),
            screenshot_path: None,
            artifact_paths: variant_paths,
            warnings: variant_warnings.into_iter().take(50).collect(),
        });
    }
    artifacts.sort_by(|left, right| left.path.cmp(&right.path));
    let mut metadata = Metadata::new();
    metadata.insert(
        "build".to_owned(),
        json!({
            "tailwind_from_source": false,
            "styles": source.config.styles.as_str(),
            "entry": source.entry_relative,
            "base_path": source.config.base_path,
        }),
    );
    metadata.insert(
        "adapter".to_owned(),
        json!({
            "name": "static-html",
            "version": STATIC_HTML_ADAPTER_VERSION,
            "protocol_version": RENDERER_PROTOCOL_VERSION,
            "preview_only": true,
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
        warnings: top_warnings.into_iter().take(MAX_WARNINGS).collect(),
        metadata,
    })
}

fn run() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--version" || arg == "-V") {
        println!(
            "atrium-renderer-static-html {STATIC_HTML_ADAPTER_VERSION} (protocol {RENDERER_PROTOCOL_VERSION})"
        );
        return ExitCode::SUCCESS;
    }
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!(
            "atrium-renderer-static-html {STATIC_HTML_ADAPTER_VERSION}: renderer protocol v1 static HTML/CSS/SVG adapter"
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
    if request.adapter != RendererAdapter::StaticHtml {
        return emit_failure(AdapterFailure::new(
            RendererErrorCode::ProtocolError,
            "Request was routed to the wrong adapter.",
        ));
    }
    if let Err(issues) = request.validate() {
        let _ = issues;
        return emit_failure(AdapterFailure::new(
            RendererErrorCode::ConfigInvalid,
            "Render request failed validation.",
        ));
    }
    let config = match parse_config(&request) {
        Ok(config) => config,
        Err(failure) => return emit_failure(failure),
    };
    emit_progress(RenderPhase::Validate, 10.0);
    let source = match validate_source(&request, config) {
        Ok(source) => source,
        Err(failure) => return emit_failure(failure),
    };
    emit_progress(RenderPhase::Validate, 100.0);
    match request.action {
        RenderAction::Validate => {
            emit_progress(RenderPhase::Normalize, 100.0);
            let manifest = match validate_action(&request, &source) {
                Ok(manifest) => manifest,
                Err(failure) => return emit_failure(failure),
            };
            emit_log(
                LogLevel::Info,
                &format!("static-html validated {} files", source.files.len()),
            );
            emit_result(manifest)
        }
        RenderAction::Render => {
            emit_progress(RenderPhase::Build, 25.0);
            emit_progress(RenderPhase::Render, 60.0);
            let manifest = match render_action(&request, &source) {
                Ok(manifest) => manifest,
                Err(failure) => return emit_failure(failure),
            };
            emit_progress(RenderPhase::Normalize, 100.0);
            emit_log(
                LogLevel::Info,
                &format!(
                    "static-html rendered {} variants with {} artifacts",
                    manifest.variants.len(),
                    manifest.artifacts.len()
                ),
            );
            emit_result(manifest)
        }
    }
}

fn main() -> ExitCode {
    run()
}
