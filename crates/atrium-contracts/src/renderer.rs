//! Renderer adapter protocol v1 (NDJSON request/response, manifest, variants and error classes).
//!
//! `atrium-renderer` launches an external adapter process in the worker sandbox and sends one JSON
//! request line on stdin. The adapter writes newline-delimited JSON messages to stdout: `log`,
//! `progress` and exactly one terminal `result` (with manifest) or `error`. Unknown message types
//! are ignored within protocol v1; malformed lines fail with `protocol_error` (infrastructure).
//! Manifest artifact paths are relative POSIX paths under the output directory; absolute paths,
//! `..`, drive prefixes, symlinks, undeclared files and count/size/hash violations are rejected.
//! Within v1 additive manifest fields and new optional request fields are allowed and consumers
//! ignore unknown fields; incompatible changes bump `protocol_version`/`manifest_version`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::Metadata;
use crate::domain::ProtocolFailureClass;
use crate::ids::{ProjectId, RenderRequestId, Sha256Hash};
use crate::time::Timestamp;
use crate::validation::{
    Validate, ValidationIssue, is_safe_relative_posix_path, push_bounds, push_optional_text,
    push_required_text, sort_issues,
};

/// Renderer adapter protocol major version.
pub const RENDERER_PROTOCOL_VERSION: u32 = 1;
/// Bound the per-protocol diagnostics for all adapters in a worker assessment.
pub const MAX_RENDERER_PROTOCOLS: usize = 8;
/// Normalized manifest schema version.
pub const MANIFEST_VERSION: u32 = 1;
/// Minimum accepted variant viewport dimension in CSS pixels.
pub const MIN_VIEWPORT_DIMENSION: u32 = 240;
/// Maximum accepted variant viewport dimension in CSS pixels.
pub const MAX_VIEWPORT_DIMENSION: u32 = 7680;
/// Maximum accepted device scale factor.
pub const MAX_DEVICE_SCALE_FACTOR: f64 = 8.0;
/// Deterministic source snapshot directory name inside the renderer workspace/current directory.
pub const RENDERER_WORKSPACE_SOURCE_DIR: &str = "source";
/// Default relative output directory used by the worker bridge when building render requests.
pub const DEFAULT_RENDER_OUTPUT_DIR: &str = "out";
/// Sanitizer policy version (additive v1).
pub const RENDERER_SANITIZER_POLICY_VERSION: u32 = 1;
/// Exact restrictive preview CSP baseline from `docs/SECURITY.md` §4.5 (shared with P4-07).
pub const RENDER_PREVIEW_CSP: &str = "default-src 'none'; img-src 'self' data:; style-src 'self'; font-src 'self'; script-src 'none'; connect-src 'none'; frame-ancestors 'self'; base-uri 'none'; form-action 'none'";
/// Minimum virtual address space accepted for adapter sandboxes (1 GiB; .NET/GC lesson).
pub const MIN_RENDER_ADDRESS_SPACE_BYTES: u64 = 1024 * 1024 * 1024;
/// Minimum per-UID `RLIMIT_NPROC` when a sandbox plan sets one (no low NPROC regression).
pub const MIN_RENDER_RLIMIT_NPROC: u64 = 4096;

/// First-party renderer adapter name.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum RendererAdapter {
    /// Static HTML/CSS/asset snapshot adapter.
    StaticHtml,
    /// Headless Chromium/Playwright web adapter.
    PlaywrightWeb,
    /// Razor/Blazor static adapter using .NET toolchain.
    BlazorStatic,
}

/// Renderer request action.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RenderAction {
    /// Validate source/config without producing final artifacts.
    Validate,
    /// Build, render and capture variants.
    Render,
}

/// Renderer progress phase.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RenderPhase {
    /// Validate source and adapter config.
    Validate,
    /// Build project assets (Tailwind/CSS/.NET release).
    Build,
    /// Serve the built output locally.
    Serve,
    /// Render routes in viewports.
    Render,
    /// Capture screenshots/previews.
    Capture,
    /// Normalize manifest and artifacts.
    Normalize,
}

/// Adapter log severity.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    /// Informational message.
    Info,
    /// Warning message.
    Warn,
    /// Error message.
    Error,
}

/// One render request sent to an adapter on stdin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RenderRequest {
    /// Protocol major version (must be 1).
    pub protocol_version: u32,
    /// `UUIDv7` request correlation id.
    pub request_id: RenderRequestId,
    /// Validate or render action.
    pub action: RenderAction,
    /// Selected adapter.
    pub adapter: RendererAdapter,
    /// Adapter-specific configuration object.
    #[serde(default)]
    pub adapter_config: Metadata,
    /// Source project context.
    pub project: RenderProject,
    /// Relative POSIX output directory.
    pub output_dir: String,
    /// Variants to validate/render.
    pub variants: Vec<RenderVariantRequest>,
    /// Resource and artifact limits enforced by the orchestrator.
    pub limits: RenderLimits,
}

/// Project source context for a render request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RenderProject {
    /// Project id.
    pub project_id: ProjectId,
    /// Relative source directory inside the snapshot (`"."` for the root).
    pub source_dir: String,
    /// Source commit SHA/ref requested.
    pub source_commit: String,
}

/// Viewport definition shared by requests, manifests and captures.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Viewport {
    /// Viewport width in CSS pixels (240..=7680).
    pub width: u32,
    /// Viewport height in CSS pixels (240..=7680).
    pub height: u32,
    /// Device scale factor (finite, 0.5..=8.0).
    pub device_scale_factor: f64,
}

impl Validate for Viewport {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_bounds(
            &mut issues,
            "/width",
            u64::from(self.width),
            u64::from(MIN_VIEWPORT_DIMENSION),
            u64::from(MAX_VIEWPORT_DIMENSION),
        );
        push_bounds(
            &mut issues,
            "/height",
            u64::from(self.height),
            u64::from(MIN_VIEWPORT_DIMENSION),
            u64::from(MAX_VIEWPORT_DIMENSION),
        );
        if !self.device_scale_factor.is_finite()
            || !(0.5..=MAX_DEVICE_SCALE_FACTOR).contains(&self.device_scale_factor)
        {
            issues.push(ValidationIssue::body(
                "/device_scale_factor",
                "out_of_range",
                "Must be finite and between 0.5 and 8.0.",
            ));
        }
        issues
    }
}

/// Variant request inside a render request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RenderVariantRequest {
    /// Variant id (unique within the request).
    pub id: String,
    /// Display name.
    pub name: String,
    /// Viewport to render.
    pub viewport: Viewport,
    /// Route path to render (defaults to `/`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    /// Theme name when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
}

impl Validate for RenderVariantRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/id", &self.id, 64);
        if !self.id.is_empty()
            && !self
                .id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
        {
            issues.push(ValidationIssue::body(
                "/id",
                "invalid_format",
                "Must contain only ASCII letters, digits, underscores and hyphens.",
            ));
        }
        push_required_text(&mut issues, "/name", &self.name, 120);
        for mut issue in self.viewport.validation_issues() {
            issue.path = format!("/viewport{}", issue.path);
            issues.push(issue);
        }
        if let Some(route) = self.route.as_deref()
            && !route.starts_with('/')
        {
            issues.push(ValidationIssue::body(
                "/route",
                "invalid_format",
                "Route must start with '/'.",
            ));
        }
        push_optional_text(&mut issues, "/theme", self.theme.as_deref(), 80);
        issues
    }
}

/// Resource limits for one render request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RenderLimits {
    /// Wall-clock timeout in milliseconds.
    pub wall_timeout_ms: u64,
    /// CPU time limit in seconds.
    pub cpu_seconds: u64,
    /// Memory limit in bytes.
    pub memory_bytes: u64,
    /// Virtual address-space limit in bytes (must be generous for .NET GC).
    pub address_space_bytes: u64,
    /// Maximum artifact count.
    pub max_artifacts: u64,
    /// Maximum size of one artifact in bytes.
    pub max_artifact_bytes: u64,
    /// Maximum total artifact bytes.
    pub max_total_artifact_bytes: u64,
    /// Maximum adapter stdout/stderr output in bytes.
    pub max_output_bytes: u64,
}

impl Default for RenderLimits {
    fn default() -> Self {
        Self {
            wall_timeout_ms: 180_000,
            cpu_seconds: 120,
            memory_bytes: 2_147_483_648,
            address_space_bytes: 6_442_450_944,
            max_artifacts: 200,
            max_artifact_bytes: 26_214_400,
            max_total_artifact_bytes: 134_217_728,
            max_output_bytes: 1_048_576,
        }
    }
}

impl Validate for RenderLimits {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        let checks: [(&str, u64); 8] = [
            ("/wall_timeout_ms", self.wall_timeout_ms),
            ("/cpu_seconds", self.cpu_seconds),
            ("/memory_bytes", self.memory_bytes),
            ("/address_space_bytes", self.address_space_bytes),
            ("/max_artifacts", self.max_artifacts),
            ("/max_artifact_bytes", self.max_artifact_bytes),
            ("/max_total_artifact_bytes", self.max_total_artifact_bytes),
            ("/max_output_bytes", self.max_output_bytes),
        ];
        for (path, value) in checks {
            if value == 0 {
                issues.push(ValidationIssue::body(
                    path,
                    "out_of_range",
                    "Must be greater than 0.",
                ));
            }
        }
        if self.max_artifact_bytes > self.max_total_artifact_bytes {
            issues.push(ValidationIssue::body(
                "/max_artifact_bytes",
                "out_of_range",
                "Must not exceed max_total_artifact_bytes.",
            ));
        }
        issues
    }
}

impl Validate for RenderRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.protocol_version != RENDERER_PROTOCOL_VERSION {
            issues.push(ValidationIssue::body(
                "/protocol_version",
                "invalid_enum",
                "Unsupported renderer protocol version.",
            ));
        }
        push_optional_text(
            &mut issues,
            "/project/source_dir",
            Some(&self.project.source_dir),
            512,
        );
        if !is_safe_relative_posix_path(&self.project.source_dir, true) {
            issues.push(ValidationIssue::body(
                "/project/source_dir",
                "invalid_format",
                "Must be a relative POSIX path under the source snapshot.",
            ));
        }
        if self.project.source_commit.trim().is_empty() || self.project.source_commit.len() > 128 {
            issues.push(ValidationIssue::body(
                "/project/source_commit",
                "invalid_format",
                "Must be a non-empty commit/ref up to 128 characters.",
            ));
        }
        if !is_safe_relative_posix_path(&self.output_dir, false) {
            issues.push(ValidationIssue::body(
                "/output_dir",
                "invalid_format",
                "Must be a relative POSIX output directory.",
            ));
        }
        if self.variants.is_empty() {
            issues.push(ValidationIssue::body(
                "/variants",
                "required",
                "At least one variant is required.",
            ));
        }
        let mut seen_ids = std::collections::BTreeSet::new();
        for (index, variant) in self.variants.iter().enumerate() {
            for mut issue in variant.validation_issues() {
                issue.path = format!("/variants/{index}{}", issue.path);
                issues.push(issue);
            }
            if !seen_ids.insert(variant.id.as_str()) {
                issues.push(ValidationIssue::body(
                    format!("/variants/{index}/id"),
                    "duplicate",
                    "Variant ids must be unique.",
                ));
            }
        }
        for mut issue in self.limits.validation_issues() {
            issue.path = format!("/limits{}", issue.path);
            issues.push(issue);
        }
        issues
    }
}

/// `log` NDJSON message from an adapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AdapterLogMessage {
    /// Severity.
    pub level: LogLevel,
    /// Bounded message text (redacted by orchestrator before storage/display).
    pub message: String,
}

/// `progress` NDJSON message from an adapter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AdapterProgressMessage {
    /// Current phase.
    pub phase: RenderPhase,
    /// Completion percentage (0..=100).
    pub percent: f64,
}

/// One stdout NDJSON message from an adapter. Unknown message types deserialize to `Unknown` and
/// are ignored by the orchestrator within protocol version 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AdapterMessage {
    /// Informational/warning/error log line.
    Log {
        /// Severity.
        level: LogLevel,
        /// Bounded message text.
        message: String,
    },
    /// Progress update.
    Progress {
        /// Current phase.
        phase: RenderPhase,
        /// Completion percentage.
        percent: f64,
    },
    /// Terminal success message carrying the normalized manifest.
    Result {
        /// Normalized manifest.
        manifest: RenderManifest,
    },
    /// Terminal failure message.
    Error {
        /// Typed renderer error.
        error: RendererError,
    },
    /// Unknown future message type ignored within v1.
    #[serde(other)]
    Unknown,
}

impl AdapterMessage {
    /// Returns true for terminal messages (`result` or `error`).
    #[must_use]
    pub const fn is_terminal(&self) -> bool {
        matches!(self, Self::Result { .. } | Self::Error { .. })
    }
}

/// Parses one stdout line from an adapter.
///
/// Blank lines and unknown message types return `Ok(None)`. Malformed JSON or a known message
/// with invalid fields returns a `protocol_error` classified as infrastructure; the raw line is
/// never echoed into the error message so secrets cannot leak.
///
/// # Errors
///
/// Returns a [`RendererError`] with code `protocol_error` and infrastructure classification.
pub fn parse_ndjson_line(line: &str) -> Result<Option<AdapterMessage>, RendererError> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    match serde_json::from_str::<AdapterMessage>(trimmed) {
        Ok(AdapterMessage::Unknown) => Ok(None),
        Ok(message) => Ok(Some(message)),
        Err(_) => Err(RendererError::new(
            RendererErrorCode::ProtocolError,
            false,
            "Malformed adapter NDJSON message.",
        )),
    }
}

/// Adapter descriptor carried in manifests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AdapterDescriptor {
    /// Adapter name.
    pub name: RendererAdapter,
    /// Adapter semver.
    pub version: String,
    /// Adapter protocol version.
    pub protocol_version: u32,
}

/// Normalized manifest variant entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RenderVariantManifest {
    /// Variant id matching the request.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Viewport rendered.
    pub viewport: Viewport,
    /// Route rendered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    /// Relative POSIX path of the preview HTML.
    pub preview_path: String,
    /// Relative POSIX path of the representative screenshot, when the adapter captures one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screenshot_path: Option<String>,
    /// All relative paths belonging to this variant.
    #[serde(default)]
    pub artifact_paths: Vec<String>,
    /// Non-fatal warnings for this variant.
    #[serde(default)]
    pub warnings: Vec<String>,
}

/// Artifact kind in a render manifest.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RenderArtifactKind {
    /// Screenshot image.
    Screenshot,
    /// Preview HTML document.
    PreviewHtml,
    /// PDF output.
    Pdf,
    /// CSS asset.
    Css,
    /// Other static asset.
    Asset,
    /// Captured log.
    Log,
    /// JSON metadata.
    Metadata,
}

/// Artifact entry in a render manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RenderArtifact {
    /// Relative POSIX path under the output directory.
    pub path: String,
    /// Artifact kind.
    pub kind: RenderArtifactKind,
    /// Lowercase IANA MIME type.
    pub mime: String,
    /// Content hash.
    pub sha256: Sha256Hash,
    /// Byte size.
    pub size_bytes: u64,
    /// Variant id when the artifact belongs to one variant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant_id: Option<String>,
}

/// Normalized render manifest (`manifest_version: 1`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RenderManifest {
    /// Manifest schema version (must be 1).
    pub manifest_version: u32,
    /// Request correlation id.
    pub request_id: RenderRequestId,
    /// Adapter descriptor.
    pub adapter: AdapterDescriptor,
    /// Source commit rendered.
    pub source_commit: String,
    /// Generation timestamp.
    pub generated_at: Timestamp,
    /// Rendered variants in request order.
    pub variants: Vec<RenderVariantManifest>,
    /// Produced artifacts.
    pub artifacts: Vec<RenderArtifact>,
    /// Top-level warnings.
    #[serde(default)]
    pub warnings: Vec<String>,
    /// Open metadata object (toolchain/build details).
    #[serde(default)]
    pub metadata: Metadata,
}

impl RenderManifest {
    /// Validates the manifest against its request and resource limits.
    ///
    /// Checks manifest/request identity, adapter/source match, deterministic variant order, safe
    /// relative POSIX artifact paths, unique paths, declared variant paths, artifact count and
    /// byte caps. Returns deterministically sorted issues.
    ///
    /// # Errors
    ///
    /// Returns validation issues when the manifest is invalid (`manifest_invalid`).
    pub fn validate_against(&self, request: &RenderRequest) -> Result<(), Vec<ValidationIssue>> {
        let mut issues = Vec::new();
        if self.manifest_version != MANIFEST_VERSION {
            issues.push(ValidationIssue::body(
                "/manifest_version",
                "invalid_enum",
                "Unsupported manifest version.",
            ));
        }
        if self.request_id != request.request_id {
            issues.push(ValidationIssue::body(
                "/request_id",
                "conflict",
                "Manifest request id does not match the render request.",
            ));
        }
        if self.adapter.name != request.adapter
            || self.adapter.protocol_version != RENDERER_PROTOCOL_VERSION
            || self.adapter.version.trim().is_empty()
        {
            issues.push(ValidationIssue::body(
                "/adapter",
                "conflict",
                "Manifest adapter does not match the render request.",
            ));
        }
        if self.source_commit != request.project.source_commit {
            issues.push(ValidationIssue::body(
                "/source_commit",
                "conflict",
                "Manifest source commit does not match the render request.",
            ));
        }
        validate_manifest_variants(self, request, &mut issues);
        validate_manifest_artifacts(self, request, &mut issues);
        if issues.is_empty() {
            Ok(())
        } else {
            sort_issues(&mut issues);
            Err(issues)
        }
    }
}

fn validate_manifest_variants(
    manifest: &RenderManifest,
    request: &RenderRequest,
    issues: &mut Vec<ValidationIssue>,
) {
    let variant_ids: Vec<&str> = manifest
        .variants
        .iter()
        .map(|variant| variant.id.as_str())
        .collect();
    if variant_ids.len() != request.variants.len() {
        issues.push(ValidationIssue::body(
            "/variants",
            "invalid_value",
            "Manifest must contain one variant per requested variant.",
        ));
    }
    for (index, variant) in manifest.variants.iter().enumerate() {
        let expected = request.variants.get(index);
        if expected.is_none_or(|expected| expected.id != variant.id) {
            issues.push(ValidationIssue::body(
                format!("/variants/{index}/id"),
                "invalid_value",
                "Variants must match the request order.",
            ));
        }
        if !is_safe_relative_posix_path(&variant.preview_path, false) {
            issues.push(ValidationIssue::body(
                format!("/variants/{index}/preview_path"),
                "invalid_path",
                "Must be a relative POSIX path under the output directory.",
            ));
        }
        if let Some(screenshot_path) = variant.screenshot_path.as_deref()
            && !is_safe_relative_posix_path(screenshot_path, false)
        {
            issues.push(ValidationIssue::body(
                format!("/variants/{index}/screenshot_path"),
                "invalid_path",
                "Must be a relative POSIX path under the output directory.",
            ));
        }
        for (path_index, path) in variant.artifact_paths.iter().enumerate() {
            if !is_safe_relative_posix_path(path, false) {
                issues.push(ValidationIssue::body(
                    format!("/variants/{index}/artifact_paths/{path_index}"),
                    "invalid_path",
                    "Must be a relative POSIX path under the output directory.",
                ));
            }
        }
    }
}

fn validate_manifest_artifacts(
    manifest: &RenderManifest,
    request: &RenderRequest,
    issues: &mut Vec<ValidationIssue>,
) {
    let artifact_count = manifest.artifacts.len() as u64;
    if artifact_count > request.limits.max_artifacts {
        issues.push(ValidationIssue::body(
            "/artifacts",
            "too_many",
            "Artifact count exceeds max_artifacts.",
        ));
    }
    let mut declared_paths = std::collections::BTreeSet::new();
    let mut total_bytes: u64 = 0;
    for (index, artifact) in manifest.artifacts.iter().enumerate() {
        let path_pointer = format!("/artifacts/{index}/path");
        if !is_safe_relative_posix_path(&artifact.path, false) {
            issues.push(ValidationIssue::body(
                path_pointer.clone(),
                "invalid_path",
                "Must be a relative POSIX path under the output directory.",
            ));
        }
        if !declared_paths.insert(artifact.path.as_str()) {
            issues.push(ValidationIssue::body(
                path_pointer,
                "duplicate",
                "Artifact paths must be unique.",
            ));
        }
        if artifact.size_bytes > request.limits.max_artifact_bytes {
            issues.push(ValidationIssue::body(
                format!("/artifacts/{index}/size_bytes"),
                "out_of_range",
                "Artifact exceeds max_artifact_bytes.",
            ));
        }
        total_bytes = total_bytes.saturating_add(artifact.size_bytes);
        if let Some(variant_id) = artifact.variant_id.as_deref()
            && !manifest
                .variants
                .iter()
                .any(|variant| variant.id == variant_id)
        {
            issues.push(ValidationIssue::body(
                format!("/artifacts/{index}/variant_id"),
                "invalid_value",
                "Artifact variant_id does not match a manifest variant.",
            ));
        }
        if artifact.mime.is_empty()
            || !artifact.mime.bytes().all(|byte| {
                byte.is_ascii_lowercase()
                    || byte.is_ascii_digit()
                    || matches!(byte, b'/' | b'+' | b'.' | b'-')
            })
            || !artifact.mime.contains('/')
        {
            issues.push(ValidationIssue::body(
                format!("/artifacts/{index}/mime"),
                "invalid_format",
                "Must be a lowercase IANA MIME type.",
            ));
        }
    }
    if total_bytes > request.limits.max_total_artifact_bytes {
        issues.push(ValidationIssue::body(
            "/artifacts",
            "out_of_range",
            "Total artifact bytes exceed max_total_artifact_bytes.",
        ));
    }
    if request.action == RenderAction::Validate {
        // `validate` produces no output files; paths are planned/checked by the core rules and
        // output-tree emptiness is enforced by the orchestrator.
        return;
    }
    for (index, variant) in manifest.variants.iter().enumerate() {
        let in_variant_paths = |path: &str| variant.artifact_paths.iter().any(|p| p == path);
        if !in_variant_paths(&variant.preview_path) {
            issues.push(ValidationIssue::body(
                format!("/variants/{index}/preview_path"),
                "invalid_value",
                "Preview path must be declared in artifact_paths.",
            ));
        }
        if let Some(screenshot_path) = variant.screenshot_path.as_deref()
            && !in_variant_paths(screenshot_path)
        {
            issues.push(ValidationIssue::body(
                format!("/variants/{index}/screenshot_path"),
                "invalid_value",
                "Screenshot path must be declared in artifact_paths.",
            ));
        }
        for path in &variant.artifact_paths {
            if !declared_paths.contains(path.as_str()) {
                issues.push(ValidationIssue::body(
                    format!("/variants/{index}/artifact_paths"),
                    "invalid_value",
                    "Variant path is not declared in manifest artifacts.",
                ));
            }
        }
    }
}

/// Renderer error code table from `docs/CONTRACTS.md` §7.2 with classification mapping.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RendererErrorCode {
    /// Toolchain (dotnet/node/etc.) not resolved in sandbox (infrastructure).
    ToolchainMissing,
    /// Toolchain version does not match project profile (infrastructure).
    ToolchainMismatch,
    /// Sandbox unavailable (infrastructure).
    SandboxUnavailable,
    /// Sandbox failed to start (infrastructure).
    SandboxStartFailed,
    /// Sandbox resource limit exceeded (infrastructure).
    SandboxLimitExceeded,
    /// Wall/CPU timeout (infrastructure).
    Timeout,
    /// Out of memory (infrastructure).
    Oom,
    /// Output byte cap exceeded (infrastructure).
    OutputLimit,
    /// Adapter process crashed (infrastructure).
    RendererCrash,
    /// Malformed NDJSON/protocol violation (infrastructure).
    ProtocolError,
    /// Manifest failed validation (infrastructure).
    ManifestInvalid,
    /// Artifact IO failure (infrastructure).
    ArtifactIoFailed,
    /// Artifact hash mismatch (infrastructure).
    HashMismatch,
    /// Project build failed (task).
    BuildFailed,
    /// Project adapter profile config invalid (task).
    ConfigInvalid,
    /// Validate action found source/config violations (task).
    ValidationFailed,
    /// Renderer binary/adapters out of sync with expected build (infrastructure).
    RendererStaleBuild,
}

impl RendererErrorCode {
    /// Returns the classification required by the contract table.
    #[must_use]
    pub const fn classification(self) -> ProtocolFailureClass {
        match self {
            Self::BuildFailed | Self::ConfigInvalid | Self::ValidationFailed => {
                ProtocolFailureClass::Task
            }
            Self::ToolchainMissing
            | Self::ToolchainMismatch
            | Self::SandboxUnavailable
            | Self::SandboxStartFailed
            | Self::SandboxLimitExceeded
            | Self::Timeout
            | Self::Oom
            | Self::OutputLimit
            | Self::RendererCrash
            | Self::ProtocolError
            | Self::ManifestInvalid
            | Self::ArtifactIoFailed
            | Self::HashMismatch
            | Self::RendererStaleBuild => ProtocolFailureClass::Infrastructure,
        }
    }

    /// Returns the stable `snake_case` code string.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ToolchainMissing => "toolchain_missing",
            Self::ToolchainMismatch => "toolchain_mismatch",
            Self::SandboxUnavailable => "sandbox_unavailable",
            Self::SandboxStartFailed => "sandbox_start_failed",
            Self::SandboxLimitExceeded => "sandbox_limit_exceeded",
            Self::Timeout => "timeout",
            Self::Oom => "oom",
            Self::OutputLimit => "output_limit",
            Self::RendererCrash => "renderer_crash",
            Self::ProtocolError => "protocol_error",
            Self::ManifestInvalid => "manifest_invalid",
            Self::ArtifactIoFailed => "artifact_io_failed",
            Self::HashMismatch => "hash_mismatch",
            Self::BuildFailed => "build_failed",
            Self::ConfigInvalid => "config_invalid",
            Self::ValidationFailed => "validation_failed",
            Self::RendererStaleBuild => "renderer_stale_build",
        }
    }
}

/// Typed renderer error object emitted by adapters or synthesized by the orchestrator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RendererError {
    /// Error code from the renderer protocol table.
    pub code: RendererErrorCode,
    /// Proposed classification; must equal `code.classification()`.
    pub classification: ProtocolFailureClass,
    /// Advisory retryability flag.
    pub retryable: bool,
    /// Short message (never contains secrets or host paths).
    pub message: String,
    /// Optional structured details.
    #[serde(default)]
    pub details: Metadata,
}

impl RendererError {
    /// Creates an error with the classification derived from the code.
    #[must_use]
    pub fn new(code: RendererErrorCode, retryable: bool, message: impl Into<String>) -> Self {
        Self {
            code,
            classification: code.classification(),
            retryable,
            message: message.into(),
            details: Metadata::new(),
        }
    }

    /// Validates that the proposed classification matches the contract mapping.
    ///
    /// # Errors
    ///
    /// Returns a validation issue when classification is mismatched or the message is empty.
    pub fn validate(&self) -> Result<(), Vec<ValidationIssue>> {
        let mut issues = Vec::new();
        if self.classification != self.code.classification() {
            issues.push(ValidationIssue::body(
                "/classification",
                "invalid_value",
                "Classification does not match the renderer error code.",
            ));
        }
        if self.message.trim().is_empty() {
            issues.push(ValidationIssue::body(
                "/message",
                "required",
                "Message must not be empty.",
            ));
        }
        if self.message.chars().count() > 2000 {
            issues.push(ValidationIssue::body(
                "/message",
                "too_long",
                "Message must be at most 2000 characters.",
            ));
        }
        if issues.is_empty() {
            Ok(())
        } else {
            sort_issues(&mut issues);
            Err(issues)
        }
    }
}

/// Adapter registration/capability descriptor advertised by a worker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RendererRegistration {
    /// Adapter name.
    pub name: RendererAdapter,
    /// Adapter semantic version, including any build metadata.
    #[schemars(length(min = 1, max = 64))]
    pub adapter_version: String,
    /// Distinct positive protocol major versions.
    #[schemars(with = "Vec<std::num::NonZeroU32>")]
    #[schemars(length(min = 1, max = MAX_RENDERER_PROTOCOLS), extend("uniqueItems" = true))]
    pub protocol_versions: Vec<u32>,
}

/// Validate the same adapter list for registration, heartbeat and server policy.
/// A worker without manual rendering support may advertise an empty list.
#[must_use]
pub fn renderer_registration_issues(
    registrations: &[RendererRegistration],
    prefix: &str,
) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    if registrations.len() > crate::updates::FIRST_PARTY_RENDERERS.len() {
        issues.push(ValidationIssue::body(
            prefix,
            "too_many",
            "Provide at most one registration per adapter.",
        ));
        return issues;
    }
    let mut seen = std::collections::BTreeSet::new();
    for (index, registration) in registrations.iter().enumerate() {
        let path = format!("{prefix}/{index}");
        if !seen.insert(registration.name) {
            issues.push(ValidationIssue::body(
                format!("{path}/name"),
                "duplicate",
                "Renderer adapters must be unique.",
            ));
        }
        validate_adapter_versions(
            &mut issues,
            &path,
            &registration.adapter_version,
            &registration.protocol_versions,
        );
    }
    issues
}

pub(crate) fn validate_adapter_versions(
    issues: &mut Vec<ValidationIssue>,
    path: &str,
    version: &str,
    protocols: &[u32],
) {
    if crate::updates::SemVer::parse(version).is_none() {
        issues.push(ValidationIssue::body(
            format!("{path}/adapter_version"),
            "invalid_format",
            "Adapter version must be a semantic version of at most 64 characters.",
        ));
    }
    if !(1..=MAX_RENDERER_PROTOCOLS).contains(&protocols.len())
        || protocols
            .iter()
            .enumerate()
            .any(|(i, v)| *v == 0 || protocols[..i].contains(v))
    {
        issues.push(ValidationIssue::body(
            format!("{path}/protocol_versions"),
            "invalid_value",
            format!("Provide 1 to {MAX_RENDERER_PROTOCOLS} distinct positive protocol versions."),
        ));
    }
}

/// Validates that a renderer error classification matches its code.
///
/// # Errors
///
/// Returns the renderer error when the classification is mismatched or unknown; the orchestrator
/// converts this into a `protocol_error`.
pub fn validate_renderer_error(error: &RendererError) -> Result<(), RendererError> {
    if error.classification != error.code.classification() {
        return Err(RendererError::new(
            RendererErrorCode::ProtocolError,
            false,
            "Renderer error classification does not match its code.",
        ));
    }
    Ok(())
}

/// Renderer sandbox mode advertised by a worker or requested in a sandbox plan.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RendererSandboxMode {
    /// Linux/WSL bubblewrap namespaces, mounts and limits.
    Bubblewrap,
    /// Docker container sandbox (non-root, network none, read-only).
    Docker,
    /// Dev/Windows fallback process containment, explicitly not a security boundary.
    Process,
}

impl RendererSandboxMode {
    /// Stable `snake_case` name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Bubblewrap => "bubblewrap",
            Self::Docker => "docker",
            Self::Process => "process",
        }
    }

    /// True only for modes that provide a real filesystem/network security boundary.
    #[must_use]
    pub const fn is_security_boundary_capable(self) -> bool {
        matches!(self, Self::Bubblewrap | Self::Docker)
    }
}

/// Network policy for a renderer sandbox plan. Host/external egress is never representable.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RenderNetworkPolicy {
    /// No network interfaces beyond the namespace baseline.
    Disabled,
    /// Isolated loopback inside the sandbox network namespace only (no host/external egress).
    IsolatedLoopback,
}

/// Access mode for one sandbox mount.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RenderMountAccess {
    /// Read-only mount.
    ReadOnly,
    /// Writable mount (fresh output directory, isolated temp/home/cache scratch only).
    ReadWrite,
}

/// Logical kind of sandbox mount (host home/ssh/docker socket kinds are deliberately absent).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RenderMountKind {
    /// Sanitized read-only source snapshot.
    Source,
    /// Fresh writable output directory.
    Output,
    /// Read-only project-local toolchain.
    Toolchain,
    /// Project-local dependency cache (read-only or isolated scratch).
    Cache,
    /// Isolated temporary directory.
    Temp,
    /// Isolated per-run HOME directory.
    Home,
    /// Minimal read-only system runtime directories.
    System,
}

/// One declarative sandbox mount.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RendererSandboxMount {
    /// Logical mount kind.
    pub kind: RenderMountKind,
    /// Logical source label (never a host secret path; plans use validated paths internally).
    pub source: String,
    /// Absolute target path inside the sandbox namespace.
    pub target: String,
    /// Mount access mode.
    pub access: RenderMountAccess,
}

impl Validate for RendererSandboxMount {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/source", &self.source, 512);
        push_required_text(&mut issues, "/target", &self.target, 512);
        if !self.target.starts_with('/')
            || self.target.contains("..")
            || self.target.contains('\0')
            || self.target.ends_with('/')
        {
            issues.push(ValidationIssue::body(
                "/target",
                "invalid_format",
                "Mount target must be a clean absolute POSIX path.",
            ));
        }
        match self.kind {
            RenderMountKind::Source | RenderMountKind::Toolchain | RenderMountKind::System => {
                if self.access != RenderMountAccess::ReadOnly {
                    issues.push(ValidationIssue::body(
                        "/access",
                        "invalid_value",
                        "Source/toolchain/system mounts must be read-only.",
                    ));
                }
            }
            RenderMountKind::Output => {
                if self.access != RenderMountAccess::ReadWrite {
                    issues.push(ValidationIssue::body(
                        "/access",
                        "invalid_value",
                        "The fresh output mount must be writable.",
                    ));
                }
            }
            RenderMountKind::Cache | RenderMountKind::Temp | RenderMountKind::Home => {}
        }
        issues
    }
}

/// Sandbox resource limits enforced below the protocol-level artifact limits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RendererSandboxLimits {
    /// Wall-clock timeout in milliseconds.
    pub wall_timeout_ms: u64,
    /// CPU time limit in seconds.
    pub cpu_seconds: u64,
    /// Memory limit in bytes.
    pub memory_bytes: u64,
    /// Virtual address-space limit in bytes (adequate for .NET/GC).
    pub address_space_bytes: u64,
    /// Maximum size of one written file in bytes.
    pub max_file_bytes: u64,
    /// Maximum open file descriptors.
    pub max_open_files: u32,
    /// Maximum processes/threads in the sandbox cgroup.
    pub max_processes: u32,
    /// Optional per-UID `RLIMIT_NPROC`; when present must be >= 4096 (never low).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rlimit_nproc: Option<u64>,
}

impl Default for RendererSandboxLimits {
    fn default() -> Self {
        Self {
            wall_timeout_ms: 180_000,
            cpu_seconds: 120,
            memory_bytes: 2_147_483_648,
            address_space_bytes: 6_442_450_944,
            max_file_bytes: 26_214_400,
            max_open_files: 256,
            max_processes: 128,
            rlimit_nproc: None,
        }
    }
}

impl Validate for RendererSandboxLimits {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        for (path, value) in [
            ("/wall_timeout_ms", self.wall_timeout_ms),
            ("/cpu_seconds", self.cpu_seconds),
            ("/memory_bytes", self.memory_bytes),
            ("/address_space_bytes", self.address_space_bytes),
            ("/max_file_bytes", self.max_file_bytes),
        ] {
            if value == 0 {
                issues.push(ValidationIssue::body(
                    path,
                    "out_of_range",
                    "Must be greater than 0.",
                ));
            }
        }
        if self.address_space_bytes < MIN_RENDER_ADDRESS_SPACE_BYTES
            || self.address_space_bytes < self.memory_bytes
        {
            issues.push(ValidationIssue::body(
                "/address_space_bytes",
                "out_of_range",
                "Must be at least 1 GiB and at least memory_bytes for toolchain GC/threads.",
            ));
        }
        push_bounds(
            &mut issues,
            "/max_open_files",
            u64::from(self.max_open_files),
            16,
            65_536,
        );
        push_bounds(
            &mut issues,
            "/max_processes",
            u64::from(self.max_processes),
            1,
            65_536,
        );
        if let Some(nproc) = self.rlimit_nproc
            && nproc < MIN_RENDER_RLIMIT_NPROC
        {
            issues.push(ValidationIssue::body(
                "/rlimit_nproc",
                "out_of_range",
                "Do not set a low per-UID RLIMIT_NPROC with bubblewrap user namespaces.",
            ));
        }
        issues
    }
}

/// Declarative renderer sandbox plan with security invariants validated by [`Validate`].
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RendererSandboxPlan {
    /// Sandbox mode.
    pub mode: RendererSandboxMode,
    /// True only when the plan is a real filesystem/network security boundary.
    pub security_boundary: bool,
    /// True only for dev/Windows process fallback plans.
    pub dev_only: bool,
    /// Network policy (host/external egress is never allowed).
    pub network: RenderNetworkPolicy,
    /// True when loopback is isolated inside the sandbox network namespace.
    pub loopback_isolated: bool,
    /// True when the sanitized source snapshot is mounted read-only.
    pub source_read_only: bool,
    /// True when a fresh writable output directory is provided.
    pub output_writable: bool,
    /// Must be false: host HOME is never exposed.
    pub host_home_exposed: bool,
    /// Must be false: Docker socket is never exposed.
    pub docker_socket_exposed: bool,
    /// Must be false: SSH agent is never exposed.
    pub ssh_agent_exposed: bool,
    /// Complete allowlisted environment keys passed to the adapter.
    #[serde(default)]
    pub env_keys: Vec<String>,
    /// Declarative mounts (source read-only + fresh output writable + isolated temp/home).
    #[serde(default)]
    pub mounts: Vec<RendererSandboxMount>,
    /// Sandbox resource limits.
    pub limits: RendererSandboxLimits,
    /// Protocol-level artifact/output limits.
    pub render_limits: RenderLimits,
}

impl Validate for RendererSandboxPlan {
    #[allow(clippy::too_many_lines)]
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.mode.is_security_boundary_capable() {
            if !self.security_boundary {
                issues.push(ValidationIssue::body(
                    "/security_boundary",
                    "invalid_value",
                    "Bubblewrap/Docker plans must be security boundaries.",
                ));
            }
        } else {
            if !self.dev_only {
                issues.push(ValidationIssue::body(
                    "/dev_only",
                    "invalid_value",
                    "Process mode must be labelled dev-only.",
                ));
            }
            if self.security_boundary {
                issues.push(ValidationIssue::body(
                    "/security_boundary",
                    "invalid_value",
                    "Process mode is not a security boundary.",
                ));
            }
        }
        if !self.loopback_isolated {
            issues.push(ValidationIssue::body(
                "/loopback_isolated",
                "invalid_value",
                "Loopback must be isolated inside the sandbox namespace.",
            ));
        }
        if !self.source_read_only {
            issues.push(ValidationIssue::body(
                "/source_read_only",
                "invalid_value",
                "Source snapshot must be mounted read-only.",
            ));
        }
        if !self.output_writable {
            issues.push(ValidationIssue::body(
                "/output_writable",
                "invalid_value",
                "Fresh output directory must be writable.",
            ));
        }
        for (path, exposed, message) in [
            (
                "/host_home_exposed",
                self.host_home_exposed,
                "Host HOME must not be exposed.",
            ),
            (
                "/docker_socket_exposed",
                self.docker_socket_exposed,
                "Docker socket must not be exposed.",
            ),
            (
                "/ssh_agent_exposed",
                self.ssh_agent_exposed,
                "SSH agent must not be exposed.",
            ),
        ] {
            if exposed {
                issues.push(ValidationIssue::body(path, "invalid_value", message));
            }
        }
        for (index, key) in self.env_keys.iter().enumerate() {
            if key.is_empty() || key.len() > 128 {
                issues.push(ValidationIssue::body(
                    format!("/env_keys/{index}"),
                    "invalid_format",
                    "Environment key must be 1..=128 characters.",
                ));
            } else if atrium_core::renderer::is_forbidden_adapter_env_key(key) {
                issues.push(ValidationIssue::body(
                    format!("/env_keys/{index}"),
                    "invalid_value",
                    "Host secret/credential environment variables must not be exposed.",
                ));
            }
        }
        let has_source = self
            .mounts
            .iter()
            .any(|mount| mount.kind == RenderMountKind::Source);
        let has_output = self
            .mounts
            .iter()
            .any(|mount| mount.kind == RenderMountKind::Output);
        if !self.mounts.is_empty() && (!has_source || !has_output) {
            issues.push(ValidationIssue::body(
                "/mounts",
                "required",
                "Sandbox mounts must include a read-only source and writable output.",
            ));
        }
        for (index, mount) in self.mounts.iter().enumerate() {
            for mut issue in mount.validation_issues() {
                issue.path = format!("/mounts/{index}{}", issue.path);
                issues.push(issue);
            }
        }
        for mut issue in self.limits.validation_issues() {
            issue.path = format!("/limits{}", issue.path);
            issues.push(issue);
        }
        for mut issue in self.render_limits.validation_issues() {
            issue.path = format!("/render_limits{}", issue.path);
            issues.push(issue);
        }
        if self.limits.wall_timeout_ms != self.render_limits.wall_timeout_ms {
            issues.push(ValidationIssue::body(
                "/limits/wall_timeout_ms",
                "conflict",
                "Sandbox and protocol wall timeouts must match.",
            ));
        }
        issues
    }
}

/// First-party adapter package manifest/descriptor used for registration and version reporting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RendererAdapterPackage {
    /// Adapter name.
    pub name: RendererAdapter,
    /// Adapter semver.
    pub version: String,
    /// Supported protocol major version.
    pub protocol_version: u32,
    /// Supported actions (`validate` and/or `render`).
    pub actions: Vec<RenderAction>,
    /// Package-relative POSIX executable path/name (never a host absolute path).
    pub executable: String,
}

impl Validate for RendererAdapterPackage {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if atrium_core::renderer::SemVer::parse(&self.version).is_none() {
            issues.push(ValidationIssue::body(
                "/version",
                "invalid_format",
                "Adapter version must be a semantic version.",
            ));
        }
        if self.protocol_version != RENDERER_PROTOCOL_VERSION {
            issues.push(ValidationIssue::body(
                "/protocol_version",
                "invalid_enum",
                "Unsupported renderer protocol version.",
            ));
        }
        if self.actions.is_empty() {
            issues.push(ValidationIssue::body(
                "/actions",
                "required",
                "At least one action is required.",
            ));
        }
        let mut seen = std::collections::BTreeSet::new();
        for (index, action) in self.actions.iter().enumerate() {
            let tag = match action {
                RenderAction::Validate => "validate",
                RenderAction::Render => "render",
            };
            if !seen.insert(tag) {
                issues.push(ValidationIssue::body(
                    format!("/actions/{index}"),
                    "duplicate",
                    "Actions must be unique.",
                ));
            }
        }
        if !is_safe_relative_posix_path(&self.executable, false) {
            issues.push(ValidationIssue::body(
                "/executable",
                "invalid_format",
                "Executable must be a relative POSIX path.",
            ));
        }
        issues
    }
}

/// Allowlist sanitizer policy for preview HTML/CSS/SVG artifacts (shared with P4-07).
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RendererSanitizerPolicy {
    /// Policy version (currently 1).
    pub policy_version: u32,
    /// Strip `<script>` elements and script-like content.
    pub strip_scripts: bool,
    /// Strip inline `on*` event handler attributes.
    pub strip_event_handlers: bool,
    /// Strip `javascript:` and non-local URI schemes.
    pub strip_javascript_urls: bool,
    /// Strip `data:` URLs.
    pub strip_data_urls: bool,
    /// Strip iframes/objects/embeds/forms/meta refresh.
    pub strip_active_containers: bool,
    /// Strip external resource URLs (http(s), protocol-relative and absolute paths).
    pub strip_external_urls: bool,
    /// Strip CSS `@import`.
    pub strip_css_imports: bool,
    /// Strip CSS `url()` references.
    pub strip_css_urls: bool,
    /// Strip CSS `expression()`/`behavior`/bindings and external fonts.
    pub strip_css_expression_behavior: bool,
    /// Strip SVG scripts/foreignObject/external refs/event attributes.
    pub strip_svg_active_content: bool,
    /// Maximum accepted input bytes per artifact.
    pub max_input_bytes: u64,
    /// Maximum accepted sanitized output bytes per artifact.
    pub max_output_bytes: u64,
    /// Exact CSP policy metadata for sanitized previews.
    pub csp: String,
}

impl Default for RendererSanitizerPolicy {
    fn default() -> Self {
        Self {
            policy_version: RENDERER_SANITIZER_POLICY_VERSION,
            strip_scripts: true,
            strip_event_handlers: true,
            strip_javascript_urls: true,
            strip_data_urls: true,
            strip_active_containers: true,
            strip_external_urls: true,
            strip_css_imports: true,
            strip_css_urls: true,
            strip_css_expression_behavior: true,
            strip_svg_active_content: true,
            max_input_bytes: 16 * 1024 * 1024,
            max_output_bytes: 16 * 1024 * 1024,
            csp: RENDER_PREVIEW_CSP.to_owned(),
        }
    }
}

impl Validate for RendererSanitizerPolicy {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.policy_version != RENDERER_SANITIZER_POLICY_VERSION {
            issues.push(ValidationIssue::body(
                "/policy_version",
                "invalid_enum",
                "Unsupported sanitizer policy version.",
            ));
        }
        for (path, enabled) in [
            ("/strip_scripts", self.strip_scripts),
            ("/strip_event_handlers", self.strip_event_handlers),
            ("/strip_javascript_urls", self.strip_javascript_urls),
            ("/strip_data_urls", self.strip_data_urls),
            ("/strip_active_containers", self.strip_active_containers),
            ("/strip_external_urls", self.strip_external_urls),
            ("/strip_css_imports", self.strip_css_imports),
            ("/strip_css_urls", self.strip_css_urls),
            (
                "/strip_css_expression_behavior",
                self.strip_css_expression_behavior,
            ),
            ("/strip_svg_active_content", self.strip_svg_active_content),
        ] {
            if !enabled {
                issues.push(ValidationIssue::body(
                    path,
                    "invalid_value",
                    "Required sanitization guard must remain enabled.",
                ));
            }
        }
        if self.max_input_bytes == 0 || self.max_input_bytes > 256 * 1024 * 1024 {
            issues.push(ValidationIssue::body(
                "/max_input_bytes",
                "out_of_range",
                "Must be between 1 and 268435456 bytes.",
            ));
        }
        if self.max_output_bytes == 0 || self.max_output_bytes > self.max_input_bytes {
            issues.push(ValidationIssue::body(
                "/max_output_bytes",
                "out_of_range",
                "Must be greater than 0 and not exceed max_input_bytes.",
            ));
        }
        if self.csp != RENDER_PREVIEW_CSP {
            issues.push(ValidationIssue::body(
                "/csp",
                "invalid_value",
                "Sanitized previews must carry the restrictive preview CSP baseline.",
            ));
        }
        issues
    }
}

/// Per-artifact sanitization report recorded in manifest metadata/warnings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RendererSanitizationReport {
    /// Relative POSIX artifact path.
    pub path: String,
    /// Artifact kind.
    pub kind: RenderArtifactKind,
    /// Hash before sanitization.
    pub input_sha256: Sha256Hash,
    /// Size before sanitization.
    pub input_size_bytes: u64,
    /// Hash after sanitization.
    pub output_sha256: Sha256Hash,
    /// Size after sanitization.
    pub output_size_bytes: u64,
    /// Deterministic sanitizer warnings (bounded).
    #[serde(default)]
    pub warnings: Vec<String>,
    /// True when sanitization changed the artifact bytes.
    pub changed: bool,
    /// Sanitizer policy version applied.
    pub policy_version: u32,
}

impl Validate for RendererSanitizationReport {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if !is_safe_relative_posix_path(&self.path, false) {
            issues.push(ValidationIssue::body(
                "/path",
                "invalid_format",
                "Must be a relative POSIX path.",
            ));
        }
        if self.policy_version != RENDERER_SANITIZER_POLICY_VERSION {
            issues.push(ValidationIssue::body(
                "/policy_version",
                "invalid_enum",
                "Unsupported sanitizer policy version.",
            ));
        }
        if self.changed
            && self.input_sha256 == self.output_sha256
            && self.input_size_bytes == self.output_size_bytes
        {
            issues.push(ValidationIssue::body(
                "/changed",
                "invalid_value",
                "A changed report must differ in hash or size.",
            ));
        }
        if self.warnings.len() > 100 {
            issues.push(ValidationIssue::body(
                "/warnings",
                "too_many",
                "At most 100 warnings may be recorded.",
            ));
        }
        issues
    }
}

/// Preview CSP metadata shared by orchestrator and preview serving (P4-07).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RendererPreviewCsp {
    /// Exact CSP header value.
    pub policy: String,
    /// True when previews must be rendered in a sandboxed iframe.
    pub sandboxed_iframe: bool,
    /// Must be false: no scripts execute in previews.
    pub allow_scripts: bool,
    /// Must be false: opaque sandbox/origin isolation.
    pub allow_same_origin: bool,
}

impl Default for RendererPreviewCsp {
    fn default() -> Self {
        Self {
            policy: RENDER_PREVIEW_CSP.to_owned(),
            sandboxed_iframe: true,
            allow_scripts: false,
            allow_same_origin: false,
        }
    }
}

impl Validate for RendererPreviewCsp {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.policy != RENDER_PREVIEW_CSP {
            issues.push(ValidationIssue::body(
                "/policy",
                "invalid_value",
                "CSP must equal the restrictive preview baseline.",
            ));
        }
        if !self.sandboxed_iframe {
            issues.push(ValidationIssue::body(
                "/sandboxed_iframe",
                "invalid_value",
                "Previews must be sandboxed.",
            ));
        }
        if self.allow_scripts {
            issues.push(ValidationIssue::body(
                "/allow_scripts",
                "invalid_value",
                "Scripts are never allowed in previews.",
            ));
        }
        if self.allow_same_origin {
            issues.push(ValidationIssue::body(
                "/allow_same_origin",
                "invalid_value",
                "Previews must not share the app origin.",
            ));
        }
        issues
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_only_manifest_omits_screenshot_path() {
        let mut manifest: RenderManifest =
            serde_json::from_str(include_str!("../tests/fixtures/render_manifest.json")).unwrap();
        manifest.variants[0].screenshot_path = None;
        manifest.variants[0]
            .artifact_paths
            .retain(|path| path != "artifacts/desktop.png");
        manifest
            .artifacts
            .retain(|artifact| artifact.path != "artifacts/desktop.png");
        let value = serde_json::to_value(&manifest).unwrap();
        assert!(value["variants"][0].get("screenshot_path").is_none());
        let request: RenderRequest =
            serde_json::from_str(include_str!("../tests/fixtures/render_request.json")).unwrap();
        assert!(manifest.validate_against(&request).is_ok());
    }

    #[test]
    fn sandbox_plan_dto_validates_security_invariants() {
        let limits = RendererSandboxLimits::default();
        let mut plan = RendererSandboxPlan {
            mode: RendererSandboxMode::Bubblewrap,
            security_boundary: true,
            dev_only: false,
            network: RenderNetworkPolicy::IsolatedLoopback,
            loopback_isolated: true,
            source_read_only: true,
            output_writable: true,
            host_home_exposed: false,
            docker_socket_exposed: false,
            ssh_agent_exposed: false,
            env_keys: vec![
                "PATH".to_owned(),
                "HOME".to_owned(),
                "DOTNET_ADD_GLOBAL_TOOLS_TO_PATH".to_owned(),
            ],
            mounts: vec![
                RendererSandboxMount {
                    kind: RenderMountKind::Source,
                    source: "snapshot".to_owned(),
                    target: "/work/source".to_owned(),
                    access: RenderMountAccess::ReadOnly,
                },
                RendererSandboxMount {
                    kind: RenderMountKind::Output,
                    source: "output".to_owned(),
                    target: "/work/out".to_owned(),
                    access: RenderMountAccess::ReadWrite,
                },
            ],
            limits: limits.clone(),
            render_limits: RenderLimits::default(),
        };
        assert!(plan.validate().is_ok());
        plan.mode = RendererSandboxMode::Process;
        assert!(plan.validate().is_err());
        plan.security_boundary = false;
        plan.dev_only = true;
        assert!(plan.validate().is_ok());
        plan.dev_only = false;
        assert!(plan.validate().is_err());
        plan.dev_only = true;
        plan.env_keys.push("DATABASE_URL".to_owned());
        assert!(plan.validate().is_err());
        plan.env_keys.pop();
        plan.mounts[0].access = RenderMountAccess::ReadWrite;
        assert!(plan.validate().is_err());
        let mut bad_limits = limits;
        bad_limits.rlimit_nproc = Some(128);
        bad_limits.address_space_bytes = 1024;
        let issues = bad_limits.validate().unwrap_err();
        assert!(
            issues
                .iter()
                .any(|issue| issue.path == "/address_space_bytes")
        );
        assert!(issues.iter().any(|issue| issue.path == "/rlimit_nproc"));
    }

    #[test]
    fn adapter_package_and_sanitizer_policy_validate() {
        let package = RendererAdapterPackage {
            name: RendererAdapter::StaticHtml,
            version: "0.1.0".to_owned(),
            protocol_version: 1,
            actions: vec![RenderAction::Validate, RenderAction::Render],
            executable: "bin/static-html".to_owned(),
        };
        assert!(package.validate().is_ok());
        let mut bad_package = package;
        bad_package.version = "latest".to_owned();
        bad_package.executable = "../escape".to_owned();
        bad_package.actions.clear();
        let issues = bad_package.validate().unwrap_err();
        assert!(issues.iter().any(|issue| issue.path == "/version"));
        assert!(issues.iter().any(|issue| issue.path == "/executable"));
        assert!(issues.iter().any(|issue| issue.path == "/actions"));

        let policy = RendererSanitizerPolicy::default();
        assert!(policy.validate().is_ok());
        let mut weak = policy.clone();
        weak.strip_scripts = false;
        weak.csp = "default-src *".to_owned();
        let issues = weak.validate().unwrap_err();
        assert!(issues.iter().any(|issue| issue.path == "/strip_scripts"));
        assert!(issues.iter().any(|issue| issue.path == "/csp"));

        let csp = RendererPreviewCsp::default();
        assert!(csp.validate().is_ok());
        assert_eq!(csp.policy, RENDER_PREVIEW_CSP);
        let mut bad_csp = csp;
        bad_csp.allow_scripts = true;
        bad_csp.allow_same_origin = true;
        bad_csp.sandboxed_iframe = false;
        assert!(bad_csp.validate().is_err());

        let report = RendererSanitizationReport {
            path: "variants/desktop/index.html".to_owned(),
            kind: RenderArtifactKind::PreviewHtml,
            input_sha256: Sha256Hash::parse(
                "sha256:1111111111111111111111111111111111111111111111111111111111111111",
            )
            .unwrap(),
            input_size_bytes: 10,
            output_sha256: Sha256Hash::parse(
                "sha256:2222222222222222222222222222222222222222222222222222222222222222",
            )
            .unwrap(),
            output_size_bytes: 8,
            warnings: vec!["removed <script> element".to_owned()],
            changed: true,
            policy_version: RENDERER_SANITIZER_POLICY_VERSION,
        };
        assert!(report.validate().is_ok());
    }

    #[test]
    fn additive_renderer_dtos_json_roundtrip_and_strictness() {
        let plan = RendererSandboxPlan {
            mode: RendererSandboxMode::Docker,
            security_boundary: true,
            dev_only: false,
            network: RenderNetworkPolicy::Disabled,
            loopback_isolated: true,
            source_read_only: true,
            output_writable: true,
            host_home_exposed: false,
            docker_socket_exposed: false,
            ssh_agent_exposed: false,
            env_keys: vec![
                "PATH".to_owned(),
                "DOTNET_ADD_GLOBAL_TOOLS_TO_PATH".to_owned(),
            ],
            mounts: vec![
                RendererSandboxMount {
                    kind: RenderMountKind::Source,
                    source: "snapshot".to_owned(),
                    target: "/work/source".to_owned(),
                    access: RenderMountAccess::ReadOnly,
                },
                RendererSandboxMount {
                    kind: RenderMountKind::Output,
                    source: "output".to_owned(),
                    target: "/work/out".to_owned(),
                    access: RenderMountAccess::ReadWrite,
                },
            ],
            limits: RendererSandboxLimits::default(),
            render_limits: RenderLimits::default(),
        };
        assert!(plan.validate().is_ok());
        let value = serde_json::to_value(&plan).unwrap();
        let parsed: RendererSandboxPlan = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(parsed, plan);
        assert_eq!(value["limits"]["rlimit_nproc"], serde_json::Value::Null);
        let mut extra = value;
        extra["unknown"] = serde_json::json!(true);
        assert!(serde_json::from_value::<RendererSandboxPlan>(extra).is_err());

        let policy = RendererSanitizerPolicy::default();
        assert!(policy.validate().is_ok());
        let parsed: RendererSanitizerPolicy =
            serde_json::from_value(serde_json::to_value(&policy).unwrap()).unwrap();
        assert_eq!(parsed, policy);
        let csp = RendererPreviewCsp::default();
        let parsed: RendererPreviewCsp =
            serde_json::from_value(serde_json::to_value(&csp).unwrap()).unwrap();
        assert_eq!(parsed, csp);

        let package = RendererAdapterPackage {
            name: RendererAdapter::StaticHtml,
            version: "0.1.0".to_owned(),
            protocol_version: 1,
            actions: vec![RenderAction::Validate, RenderAction::Render],
            executable: "bin/static-html".to_owned(),
        };
        let parsed: RendererAdapterPackage =
            serde_json::from_value(serde_json::to_value(&package).unwrap()).unwrap();
        assert_eq!(parsed, package);

        let report = RendererSanitizationReport {
            path: "variants/desktop/index.html".to_owned(),
            kind: RenderArtifactKind::PreviewHtml,
            input_sha256: Sha256Hash::parse(
                "sha256:1111111111111111111111111111111111111111111111111111111111111111",
            )
            .unwrap(),
            input_size_bytes: 10,
            output_sha256: Sha256Hash::parse(
                "sha256:2222222222222222222222222222222222222222222222222222222222222222",
            )
            .unwrap(),
            output_size_bytes: 8,
            warnings: vec!["removed <script> element".to_owned()],
            changed: true,
            policy_version: RENDERER_SANITIZER_POLICY_VERSION,
        };
        let parsed: RendererSanitizationReport =
            serde_json::from_value(serde_json::to_value(&report).unwrap()).unwrap();
        assert_eq!(parsed, report);
        // New DTOs remain additively present within protocol v1.
        assert_eq!(RENDERER_PROTOCOL_VERSION, 1);
        assert_eq!(MANIFEST_VERSION, 1);
    }
}
