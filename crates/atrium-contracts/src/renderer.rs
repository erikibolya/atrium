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
/// Normalized manifest schema version.
pub const MANIFEST_VERSION: u32 = 1;
/// Minimum accepted variant viewport dimension in CSS pixels.
pub const MIN_VIEWPORT_DIMENSION: u32 = 240;
/// Maximum accepted variant viewport dimension in CSS pixels.
pub const MAX_VIEWPORT_DIMENSION: u32 = 7680;
/// Maximum accepted device scale factor.
pub const MAX_DEVICE_SCALE_FACTOR: f64 = 8.0;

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
    /// Relative POSIX path of the representative screenshot.
    pub screenshot_path: String,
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
        if !is_safe_relative_posix_path(&variant.screenshot_path, false) {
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
    for (index, variant) in manifest.variants.iter().enumerate() {
        let in_variant_paths = |path: &str| variant.artifact_paths.iter().any(|p| p == path);
        if !in_variant_paths(&variant.preview_path) {
            issues.push(ValidationIssue::body(
                format!("/variants/{index}/preview_path"),
                "invalid_value",
                "Preview path must be declared in artifact_paths.",
            ));
        }
        if !in_variant_paths(&variant.screenshot_path) {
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
pub struct RendererRegistration {
    /// Adapter name.
    pub name: RendererAdapter,
    /// Adapter semver.
    pub adapter_version: String,
    /// Supported protocol major versions.
    pub protocol_versions: Vec<u32>,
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
