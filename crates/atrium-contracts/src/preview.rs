//! Additive wire contracts for sanitized preview serving and rebuild recovery (P4-07).
//!
//! Preview descriptors expose the fixed restrictive CSP/header contract and artifact state
//! without ever exposing storage keys, blob paths, secrets or content hashes as capability URLs.
//! Rebuild request/response/job DTOs are strict (`deny_unknown_fields`) and UUIDv7-typed.

use std::borrow::Cow;
use std::fmt;
use std::str::FromStr;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::common::Metadata;
use crate::design::{DesignRenderJobId, DesignRoundId};
use crate::domain::FailureClass;
use crate::ids::{
    AccountId, ArtifactId, CommandId, DesignStudyId, DesignVariantId, LivePreviewSessionId,
    ProjectId, Sha256Hash, UUID_V7_PATTERN, is_canonical_uuid_v7,
};
use crate::renderer::{RENDER_PREVIEW_CSP, RendererAdapter};
use crate::time::Timestamp;
use crate::validation::{Validate, ValidationIssue, push_optional_text};

/// Maximum rebuild attempts (worker render dispatches) per rebuild job before terminal state.
pub const PREVIEW_REBUILD_MAX_ATTEMPTS: u32 = 3;
/// Maximum characters accepted for an optional manual rebuild reason.
pub const MAX_PREVIEW_REBUILD_REASON_CHARS: usize = 500;
/// Feature-flag environment key for the optional live preview host (disabled by default).
pub const PREVIEW_LIVE_ENABLED_ENV: &str = "ATRIUM_LIVE_PREVIEW_ENABLED";
/// Optional dedicated preview origin environment key (`scheme://host[:port]`).
pub const PREVIEW_ORIGIN_ENV: &str = "ATRIUM_PREVIEW_ORIGIN";
/// Environment key holding the per-deployment secret used to sign per-session live-preview
/// proxy URLs. Required (minimum 32 characters) before the live-preview proxy is available.
pub const LIVE_PREVIEW_PROXY_SECRET_ENV: &str = "ATRIUM_LIVE_PREVIEW_PROXY_SECRET";
/// Auth mechanism contract text for a future live preview host (never tokens in URLs).
pub const LIVE_PREVIEW_AUTH_MECHANISM: &str =
    "host_only_session_cookie_preview_origin_or_authenticated_proxy";
/// Route of the disabled-by-default live preview stub.
pub const LIVE_PREVIEW_ROUTE: &str = "/api/v1/preview/live";

/// Lifecycle state of one bounded live-preview session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LivePreviewSessionStatus {
    /// The host is starting the isolated preview instance.
    Starting,
    /// The isolated preview instance is ready and inside its TTL.
    Ready,
    /// The launch failed; the static snapshot remains the fallback.
    Failed,
    /// Stop was attempted but not confirmed; the reaper retries cleanup.
    StopFailed,
    /// Stopped by a human, by the TTL reaper or by cleanup; kept as audit history.
    Stopped,
}

impl LivePreviewSessionStatus {
    /// Returns the stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Starting => "starting",
            Self::Ready => "ready",
            Self::Failed => "failed",
            Self::StopFailed => "stop_failed",
            Self::Stopped => "stopped",
        }
    }

    /// Parses a persisted wire status.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "starting" => Some(Self::Starting),
            "ready" => Some(Self::Ready),
            "failed" => Some(Self::Failed),
            "stop_failed" => Some(Self::StopFailed),
            "stopped" => Some(Self::Stopped),
            _ => None,
        }
    }
}

/// Bounded live-preview session metadata (never exposes tokens or host paths).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LivePreviewSessionView {
    /// Session id.
    pub id: LivePreviewSessionId,
    /// Owning design study.
    pub study_id: DesignStudyId,
    /// Previewed variant.
    pub variant_id: DesignVariantId,
    /// Bounded session status.
    pub status: LivePreviewSessionStatus,
    /// Session start timestamp.
    pub started_at: Timestamp,
    /// Clamped session expiry timestamp.
    pub expires_at: Timestamp,
    /// Stop/cleanup timestamp when stopped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stopped_at: Option<Timestamp>,
    /// Sanitized bounded failure reason when failed/stop-failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    /// Per-session signed live-preview proxy URL, present only when the session is ready, live
    /// preview is enabled and the proxy signing secret is configured. The signature is scoped to
    /// this session and its expiry; no browser cookie or bearer token is included.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_url: Option<String>,
}

/// Request to start a bounded live-preview session for one rendered variant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StartLivePreviewRequest {
    /// Rendered/approved variant to preview.
    pub variant_id: DesignVariantId,
}

/// Status response for one study's live preview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LivePreviewStatusView {
    /// True only when the feature and isolated host are explicitly enabled/configured.
    pub enabled: bool,
    /// Latest session for the study, when one was ever started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<LivePreviewSessionView>,
}

/// Typed availability/health state of a preview artifact.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum PreviewArtifactState {
    /// Metadata and blob exist, are live, and match the recorded hash/size.
    Available,
    /// Artifact metadata or stored blob is absent.
    Missing,
    /// Stored blob failed hash/size verification or containment checks.
    Corrupt,
    /// Artifact metadata is soft-deleted.
    Deleted,
    /// Artifact metadata is a purged tombstone.
    Purged,
    /// Artifact retention window has expired.
    Expired,
    /// Artifact MIME/content is not a safe previewable type.
    Unsupported,
    /// Artifact or sanitized output exceeds the preview byte cap.
    TooLarge,
}

impl PreviewArtifactState {
    /// Returns the stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::Missing => "missing",
            Self::Corrupt => "corrupt",
            Self::Deleted => "deleted",
            Self::Purged => "purged",
            Self::Expired => "expired",
            Self::Unsupported => "unsupported",
            Self::TooLarge => "too_large",
        }
    }

    /// True only when the preview content can be served.
    #[must_use]
    pub const fn is_available(self) -> bool {
        matches!(self, Self::Available)
    }
}

/// Persisted preview rebuild job state.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum PreviewRebuildState {
    /// Job is queued for a render worker (possibly waiting for a study render slot).
    Queued,
    /// Rebuild render is running.
    Running,
    /// Rebuild succeeded and new artifact references were applied.
    Succeeded,
    /// Rebuild failed and may be retried within the attempt cap/backoff.
    Failed,
    /// Rebuild cannot be retried (attempt cap, unavailable adapter/source/config, or hard error).
    Unrecoverable,
    /// Rebuild was cancelled.
    Cancelled,
}

impl PreviewRebuildState {
    /// Returns the stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Unrecoverable => "unrecoverable",
            Self::Cancelled => "cancelled",
        }
    }

    /// Parses a persisted state label.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "queued" => Some(Self::Queued),
            "running" => Some(Self::Running),
            "succeeded" => Some(Self::Succeeded),
            "failed" => Some(Self::Failed),
            "unrecoverable" => Some(Self::Unrecoverable),
            "cancelled" => Some(Self::Cancelled),
            _ => None,
        }
    }

    /// True while the job occupies the per-variant active rebuild slot.
    #[must_use]
    pub const fn is_active(self) -> bool {
        matches!(self, Self::Queued | Self::Running)
    }

    /// True when the job reached a terminal state.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Succeeded | Self::Unrecoverable | Self::Cancelled
        )
    }
}

/// What triggered a preview rebuild job.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum PreviewRebuildTrigger {
    /// Human-initiated rebuild endpoint call.
    Manual,
    /// Project recovery scan detected a missing/corrupt artifact.
    RecoveryScan,
    /// An implementation handoff recorded `pending_rebuild`.
    HandoffPendingRebuild,
}

impl PreviewRebuildTrigger {
    /// Returns the stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::RecoveryScan => "recovery_scan",
            Self::HandoffPendingRebuild => "handoff_pending_rebuild",
        }
    }
}

/// Role of an artifact referenced by a design variant or preview descriptor.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum PreviewArtifactRole {
    /// Preview HTML/SVG document.
    Preview,
    /// Screenshot image.
    Screenshot,
    /// Manifest artifact (when stored).
    Manifest,
    /// Supporting asset (CSS/image/etc.).
    Asset,
}

impl PreviewArtifactRole {
    /// Returns the stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Preview => "preview",
            Self::Screenshot => "screenshot",
            Self::Manifest => "manifest",
            Self::Asset => "asset",
        }
    }

    /// Parses a manifest/handoff role label.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "preview" => Some(Self::Preview),
            "screenshot" => Some(Self::Screenshot),
            "manifest" => Some(Self::Manifest),
            "asset" => Some(Self::Asset),
            _ => None,
        }
    }
}

/// Preview delivery/isolation mode chosen by the server contract.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum PreviewDeliveryMode {
    /// Served from the API origin with strict CSP headers and intended for an opaque sandboxed
    /// iframe (`sandbox` without `allow-scripts`/`allow-same-origin`).
    SandboxedIframeApiOrigin,
    /// Served from an explicitly configured dedicated preview origin.
    DedicatedPreviewOrigin,
}

impl PreviewDeliveryMode {
    /// Returns the stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SandboxedIframeApiOrigin => "sandboxed_iframe_api_origin",
            Self::DedicatedPreviewOrigin => "dedicated_preview_origin",
        }
    }
}

/// Fixed restrictive preview CSP metadata (must equal the SECURITY §4.5 baseline).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PreviewCspMetadata {
    /// Exact `Content-Security-Policy` header value.
    pub policy: String,
    /// True when clients must render previews in a sandboxed iframe.
    pub sandboxed_iframe: bool,
    /// Must be false: previews never execute scripts.
    pub allow_scripts: bool,
    /// Must be false: previews never share the app origin inside the iframe.
    pub allow_same_origin: bool,
    /// Empty string means the iframe uses an opaque `sandbox=""` attribute.
    pub iframe_sandbox: String,
}

impl Default for PreviewCspMetadata {
    fn default() -> Self {
        Self {
            policy: RENDER_PREVIEW_CSP.to_owned(),
            sandboxed_iframe: true,
            allow_scripts: false,
            allow_same_origin: false,
            iframe_sandbox: String::new(),
        }
    }
}

impl Validate for PreviewCspMetadata {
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
                "Previews must be rendered in a sandboxed iframe.",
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
        if !self.iframe_sandbox.is_empty() {
            issues.push(ValidationIssue::body(
                "/iframe_sandbox",
                "invalid_value",
                "The iframe sandbox must be opaque (no allow tokens).",
            ));
        }
        issues
    }
}

/// Fixed security header contract for sanitized preview responses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PreviewHeaderContract {
    /// Exact `Content-Security-Policy` value.
    pub content_security_policy: String,
    /// `X-Content-Type-Options` value (`nosniff`).
    pub x_content_type_options: String,
    /// `Cross-Origin-Resource-Policy` value (`same-origin`).
    pub cross_origin_resource_policy: String,
    /// `Cache-Control` value (`no-store`).
    pub cache_control: String,
    /// `Content-Disposition` value (`inline` for the sanitized preview path only).
    pub content_disposition: String,
}

impl Default for PreviewHeaderContract {
    fn default() -> Self {
        Self {
            content_security_policy: RENDER_PREVIEW_CSP.to_owned(),
            x_content_type_options: "nosniff".to_owned(),
            cross_origin_resource_policy: "same-origin".to_owned(),
            cache_control: "no-store".to_owned(),
            content_disposition: "inline".to_owned(),
        }
    }
}

impl Validate for PreviewHeaderContract {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        for (path, actual, expected, message) in [
            (
                "/content_security_policy",
                self.content_security_policy.as_str(),
                RENDER_PREVIEW_CSP,
                "CSP must equal the restrictive preview baseline.",
            ),
            (
                "/x_content_type_options",
                self.x_content_type_options.as_str(),
                "nosniff",
                "X-Content-Type-Options must be nosniff.",
            ),
            (
                "/cross_origin_resource_policy",
                self.cross_origin_resource_policy.as_str(),
                "same-origin",
                "Cross-Origin-Resource-Policy must be same-origin.",
            ),
            (
                "/cache_control",
                self.cache_control.as_str(),
                "no-store",
                "Preview responses must not be cached.",
            ),
            (
                "/content_disposition",
                self.content_disposition.as_str(),
                "inline",
                "Sanitized previews are served inline.",
            ),
        ] {
            if actual != expected {
                issues.push(ValidationIssue::body(path, "invalid_value", message));
            }
        }
        issues
    }
}

/// Optional live preview host contract (feature flag disabled by default).
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LivePreviewContract {
    /// True only when explicitly enabled by `ATRIUM_LIVE_PREVIEW_ENABLED=true`.
    pub enabled: bool,
    /// Dedicated preview origin when configured/required.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    /// Always false: the live preview host is opt-in and disabled by default.
    pub default_enabled: bool,
    /// Always true: every live preview request requires authentication.
    pub requires_auth: bool,
    /// Authentication mechanism contract (never tokens in URLs).
    pub auth_mechanism: String,
    /// Always false: credentials are never accepted in query strings/URLs.
    pub tokens_in_url_allowed: bool,
    /// Always true: live preview execution must be sandboxed.
    pub sandboxed_execution_required: bool,
    /// Always false: network egress is disabled by default.
    pub network_egress_default: bool,
    /// Well-known stub route checked by tests/UI.
    pub route: String,
}

impl LivePreviewContract {
    /// Returns the disabled default contract.
    #[must_use]
    pub fn disabled() -> Self {
        Self {
            enabled: false,
            origin: None,
            default_enabled: false,
            requires_auth: true,
            auth_mechanism: LIVE_PREVIEW_AUTH_MECHANISM.to_owned(),
            tokens_in_url_allowed: false,
            sandboxed_execution_required: true,
            network_egress_default: false,
            route: LIVE_PREVIEW_ROUTE.to_owned(),
        }
    }

    /// Returns the enabled contract for an explicitly configured dedicated origin.
    #[must_use]
    pub fn enabled_with_origin(origin: String) -> Self {
        Self {
            enabled: true,
            origin: Some(origin),
            ..Self::disabled()
        }
    }
}

impl Validate for LivePreviewContract {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.default_enabled {
            issues.push(ValidationIssue::body(
                "/default_enabled",
                "invalid_value",
                "Live preview must be disabled by default.",
            ));
        }
        if !self.requires_auth {
            issues.push(ValidationIssue::body(
                "/requires_auth",
                "invalid_value",
                "Live preview requires authentication.",
            ));
        }
        if self.auth_mechanism != LIVE_PREVIEW_AUTH_MECHANISM {
            issues.push(ValidationIssue::body(
                "/auth_mechanism",
                "invalid_value",
                "Live preview must use the documented cookie/proxy auth contract.",
            ));
        }
        if self.tokens_in_url_allowed {
            issues.push(ValidationIssue::body(
                "/tokens_in_url_allowed",
                "invalid_value",
                "Tokens must never be accepted in URLs or query strings.",
            ));
        }
        if !self.sandboxed_execution_required {
            issues.push(ValidationIssue::body(
                "/sandboxed_execution_required",
                "invalid_value",
                "Live preview execution must be sandboxed.",
            ));
        }
        if self.network_egress_default {
            issues.push(ValidationIssue::body(
                "/network_egress_default",
                "invalid_value",
                "Live preview network egress is disabled by default.",
            ));
        }
        if self.route != LIVE_PREVIEW_ROUTE {
            issues.push(ValidationIssue::body(
                "/route",
                "invalid_value",
                "Live preview route must match the documented stub route.",
            ));
        }
        if let Some(origin) = &self.origin {
            if !is_valid_preview_origin(origin) {
                issues.push(ValidationIssue::body(
                    "/origin",
                    "invalid_format",
                    "Preview origin must be an http(s) origin without credentials or path.",
                ));
            }
        } else if self.enabled {
            issues.push(ValidationIssue::body(
                "/origin",
                "required",
                "Enabled live preview requires a dedicated preview origin.",
            ));
        }
        issues
    }
}

/// Returns true when `origin` is a bare `http(s)://host[:port]` origin without credentials,
/// path, query or fragment.
#[must_use]
pub fn is_valid_preview_origin(origin: &str) -> bool {
    let trimmed = origin.trim();
    if trimmed.is_empty() || trimmed != origin || trimmed.len() > 256 {
        return false;
    }
    let Some((scheme, rest)) = trimmed.split_once("://") else {
        return false;
    };
    if !matches!(scheme, "http" | "https") {
        return false;
    }
    if rest.is_empty()
        || rest.contains(['/', '?', '#', '@', '\\'])
        || rest.chars().any(char::is_whitespace)
    {
        return false;
    }
    let host = rest.split(':').next().unwrap_or_default();
    if host.is_empty() {
        return false;
    }
    if let Some(port) = rest.split_once(':').map(|(_, port)| port)
        && (port.is_empty() || !port.chars().all(|ch| ch.is_ascii_digit()))
    {
        return false;
    }
    true
}

/// One artifact reference retained as rebuild provenance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PreviewArtifactRef {
    /// Artifact role.
    pub role: PreviewArtifactRole,
    /// Artifact metadata id.
    pub artifact_id: ArtifactId,
    /// Content hash when the metadata row existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<Sha256Hash>,
    /// Sniffed MIME type when the metadata row existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime: Option<String>,
    /// Byte size when the metadata row existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<u64>,
}

/// One artifact listed in a preview descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PreviewArtifactDescriptor {
    /// Artifact role.
    pub role: PreviewArtifactRole,
    /// Artifact metadata id.
    pub artifact_id: ArtifactId,
    /// Current availability/health state.
    pub state: PreviewArtifactState,
    /// Sniffed MIME type when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime: Option<String>,
    /// Content hash when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<Sha256Hash>,
    /// Byte size when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<u64>,
    /// Relative authenticated preview URL (never contains a token or query credential).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_url: Option<String>,
}

/// Sanitized preview descriptor returned by preview descriptor endpoints.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PreviewDescriptor {
    /// Owning project.
    pub project_id: ProjectId,
    /// Study id when the preview belongs to a design variant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub study_id: Option<DesignStudyId>,
    /// Design variant id when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant_id: Option<DesignVariantId>,
    /// Primary artifact id when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_id: Option<ArtifactId>,
    /// Primary artifact role when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<PreviewArtifactRole>,
    /// Availability/health state of the primary preview artifact.
    pub state: PreviewArtifactState,
    /// Primary artifact MIME when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime: Option<String>,
    /// Primary artifact content hash when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<Sha256Hash>,
    /// Primary artifact byte size when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<u64>,
    /// Relative authenticated preview URL for the primary artifact.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_url: Option<String>,
    /// All design artifacts referenced by the variant (empty for raw artifact descriptors).
    #[serde(default)]
    pub artifacts: Vec<PreviewArtifactDescriptor>,
    /// Fixed restrictive CSP metadata.
    pub csp: PreviewCspMetadata,
    /// Fixed security header contract.
    pub headers: PreviewHeaderContract,
    /// Chosen preview delivery/isolation mode.
    pub delivery: PreviewDeliveryMode,
    /// Configured dedicated preview origin when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_origin: Option<String>,
    /// Optional live preview host contract (disabled by default).
    pub live_preview: LivePreviewContract,
    /// True when the variant's implementation handoff still records `pending_rebuild`.
    #[serde(default)]
    pub handoff_pending_rebuild: bool,
    /// Latest rebuild job for the variant, when one exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_rebuild: Option<PreviewRebuildJobView>,
}

/// Strict `POST .../design/variants/{variant_id}/rebuild` request body.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PreviewRebuildRequest {
    /// Expected study revision (also accepted via `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
    /// Optional human-readable reason (bounded; redacted server-side).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl Validate for PreviewRebuildRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_optional_text(
            &mut issues,
            "/reason",
            self.reason.as_deref(),
            MAX_PREVIEW_REBUILD_REASON_CHARS,
        );
        issues
    }
}

/// Preview rebuild job id (`UUIDv7`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct PreviewRebuildJobId(Uuid);

impl PreviewRebuildJobId {
    /// Creates the identifier from a UUID value.
    #[must_use]
    pub const fn from_uuid(value: Uuid) -> Self {
        Self(value)
    }

    /// Returns the underlying UUID.
    #[must_use]
    pub const fn as_uuid(self) -> Uuid {
        self.0
    }

    /// Parses a canonical lowercase `UUIDv7` string.
    ///
    /// # Errors
    ///
    /// Returns [`PreviewIdError`] for malformed or non-v7 input.
    pub fn parse(value: &str) -> Result<Self, PreviewIdError> {
        if !is_canonical_uuid_v7(value) {
            return Err(PreviewIdError);
        }
        Uuid::parse_str(value).map(Self).map_err(|_| PreviewIdError)
    }
}

impl From<Uuid> for PreviewRebuildJobId {
    fn from(value: Uuid) -> Self {
        Self(value)
    }
}

impl From<PreviewRebuildJobId> for Uuid {
    fn from(value: PreviewRebuildJobId) -> Self {
        value.0
    }
}

impl fmt::Display for PreviewRebuildJobId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0.hyphenated())
    }
}

impl FromStr for PreviewRebuildJobId {
    type Err = PreviewIdError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl TryFrom<String> for PreviewRebuildJobId {
    type Error = PreviewIdError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<PreviewRebuildJobId> for String {
    fn from(value: PreviewRebuildJobId) -> Self {
        value.to_string()
    }
}

impl JsonSchema for PreviewRebuildJobId {
    fn schema_name() -> Cow<'static, str> {
        "PreviewRebuildJobId".into()
    }

    fn schema_id() -> Cow<'static, str> {
        concat!(module_path!(), "::PreviewRebuildJobId").into()
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "format": "uuid",
            "pattern": UUID_V7_PATTERN,
            "description": "UUIDv7 string identifier (preview rebuild job id).",
        })
    }
}

/// Error returned when parsing a preview rebuild job identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PreviewIdError;

impl fmt::Display for PreviewIdError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("identifier must be a canonical lowercase UUIDv7")
    }
}

impl std::error::Error for PreviewIdError {}

/// Preview rebuild job read model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PreviewRebuildJobView {
    /// Rebuild job id.
    pub id: PreviewRebuildJobId,
    /// Owning project.
    pub project_id: ProjectId,
    /// Owning study.
    pub study_id: DesignStudyId,
    /// Variant being recovered.
    pub variant_id: DesignVariantId,
    /// Original design round id when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round_id: Option<DesignRoundId>,
    /// Current rebuild state.
    pub state: PreviewRebuildState,
    /// What triggered the rebuild.
    pub trigger: PreviewRebuildTrigger,
    /// Dispatch/attempt count consumed so far.
    pub attempt: u32,
    /// Maximum allowed attempts for this job.
    pub max_attempts: u32,
    /// True when a failed job may be retried within the cap.
    pub retryable: bool,
    /// Backing design render job row created for the current/previous attempt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub design_render_job_id: Option<DesignRenderJobId>,
    /// Worker command id for the active/current attempt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command_id: Option<CommandId>,
    /// Idempotency key recorded for manual requests.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idempotency_key: Option<String>,
    /// Renderer adapter selected from the original plan snapshot.
    pub adapter: RendererAdapter,
    /// Source commit snapshot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_commit: Option<String>,
    /// Source ref snapshot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<String>,
    /// Artifact references captured before rebuilding.
    #[serde(default)]
    pub original_artifacts: Vec<PreviewArtifactRef>,
    /// Artifact references produced by the successful rebuild.
    #[serde(default)]
    pub rebuilt_artifacts: Vec<PreviewArtifactRef>,
    /// True when every comparable rebuilt hash equals the original hash.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_hash_equivalent: Option<bool>,
    /// Typed failure code when failed/unrecoverable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_code: Option<String>,
    /// Failure class when failed/unrecoverable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_class: Option<FailureClass>,
    /// Bounded redacted failure message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_message: Option<String>,
    /// Earliest time an automatic retry may dispatch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_attempt_at: Option<Timestamp>,
    /// Provenance metadata (original/new ids+hashes, hash equivalence, adapter version).
    #[serde(default)]
    pub provenance: Metadata,
    /// Human account that requested the rebuild (when applicable).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by: Option<AccountId>,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
    /// First attempt timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<Timestamp>,
    /// Terminal timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<Timestamp>,
}

/// Manual rebuild response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PreviewRebuildResponse {
    /// Rebuild job (new, requeued, active or terminal replay).
    pub job: PreviewRebuildJobView,
    /// True when an existing active/idempotent/terminal job was returned.
    pub replayed: bool,
}

/// Project recovery scan response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PreviewRecoveryReport {
    /// Variants inspected in the project.
    pub scanned_variants: u32,
    /// Variants missing one or more preview artifacts.
    pub missing_variants: u32,
    /// Implementation handoffs still marked `pending_rebuild`.
    pub pending_handoffs: u32,
    /// Rebuild jobs created, requeued or replayed for the detected gaps.
    #[serde(default)]
    pub jobs: Vec<PreviewRebuildJobView>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn uuid7() -> String {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(1);
        let value = COUNTER.fetch_add(1, Ordering::Relaxed);
        format!("0193b7a2-5c1e-7f30-9a44-{value:012x}")
    }

    fn job_view() -> PreviewRebuildJobView {
        let project_id = ProjectId::parse(&uuid7()).expect("project");
        let study_id = DesignStudyId::parse(&uuid7()).expect("study");
        let variant_id = DesignVariantId::parse(&uuid7()).expect("variant");
        let round_id = DesignRoundId::parse(&uuid7()).expect("round");
        let now = Timestamp::from_unix_millis(1_800_000_000_000).expect("ts");
        let artifact_id = ArtifactId::parse(&uuid7()).expect("artifact");
        let hash = Sha256Hash::parse(&format!("sha256:{}", "a".repeat(64))).expect("hash");
        PreviewRebuildJobView {
            id: PreviewRebuildJobId::parse(&uuid7()).expect("job id"),
            project_id,
            study_id,
            variant_id,
            round_id: Some(round_id),
            state: PreviewRebuildState::Succeeded,
            trigger: PreviewRebuildTrigger::Manual,
            attempt: 1,
            max_attempts: PREVIEW_REBUILD_MAX_ATTEMPTS,
            retryable: false,
            design_render_job_id: Some(DesignRenderJobId::parse(&uuid7()).expect("render job")),
            command_id: Some(CommandId::parse(&uuid7()).expect("command")),
            idempotency_key: Some("rebuild-key".to_owned()),
            adapter: RendererAdapter::StaticHtml,
            source_commit: None,
            source_ref: Some("dev".to_owned()),
            original_artifacts: vec![PreviewArtifactRef {
                role: PreviewArtifactRole::Preview,
                artifact_id,
                sha256: Some(hash.clone()),
                mime: Some("text/html".to_owned()),
                size_bytes: Some(128),
            }],
            rebuilt_artifacts: vec![PreviewArtifactRef {
                role: PreviewArtifactRole::Preview,
                artifact_id,
                sha256: Some(hash),
                mime: Some("text/html".to_owned()),
                size_bytes: Some(128),
            }],
            content_hash_equivalent: Some(true),
            failure_code: None,
            failure_class: None,
            failure_message: None,
            next_attempt_at: None,
            provenance: Metadata::new(),
            created_by: Some(AccountId::parse(&uuid7()).expect("account")),
            created_at: now,
            updated_at: now,
            started_at: Some(now),
            finished_at: Some(now),
        }
    }

    #[test]
    fn preview_csp_and_header_contract_defaults_are_exact() {
        let csp = PreviewCspMetadata::default();
        assert_eq!(csp.policy, RENDER_PREVIEW_CSP);
        assert!(csp.validate().is_ok());
        assert_eq!(
            csp.policy,
            "default-src 'none'; img-src 'self' data:; style-src 'self'; font-src 'self'; script-src 'none'; connect-src 'none'; frame-ancestors 'self'; base-uri 'none'; form-action 'none'"
        );
        let headers = PreviewHeaderContract::default();
        assert!(headers.validate().is_ok());
        assert_eq!(headers.content_security_policy, RENDER_PREVIEW_CSP);
        assert_eq!(headers.x_content_type_options, "nosniff");
        assert_eq!(headers.cross_origin_resource_policy, "same-origin");
        assert_eq!(headers.cache_control, "no-store");
        assert_eq!(headers.content_disposition, "inline");

        let mut loosened = csp.clone();
        loosened.policy = "default-src * 'unsafe-inline'".to_owned();
        assert!(loosened.validate().is_err());
        let mut scripts = csp;
        scripts.allow_scripts = true;
        assert!(scripts.validate().is_err());
        let sandbox = PreviewCspMetadata {
            allow_same_origin: true,
            ..PreviewCspMetadata::default()
        };
        assert!(sandbox.validate().is_err());

        let mut bad_headers = headers;
        bad_headers.cache_control = "public, max-age=3600".to_owned();
        assert!(bad_headers.validate().is_err());
    }

    #[test]
    fn live_preview_contract_defaults_disabled_and_validates() {
        let disabled = LivePreviewContract::disabled();
        assert!(!disabled.enabled);
        assert!(!disabled.default_enabled);
        assert!(disabled.origin.is_none());
        assert!(!disabled.tokens_in_url_allowed);
        assert!(disabled.requires_auth);
        assert!(disabled.validate().is_ok());

        let enabled =
            LivePreviewContract::enabled_with_origin("https://preview.example.test".to_owned());
        assert!(enabled.validate().is_ok());
        let mut missing_origin = enabled.clone();
        missing_origin.origin = None;
        assert!(missing_origin.validate().is_err());
        let mut url_token = enabled;
        url_token.tokens_in_url_allowed = true;
        assert!(url_token.validate().is_err());

        assert!(is_valid_preview_origin("https://preview.example.test:8443"));
        assert!(!is_valid_preview_origin(
            "https://preview.example.test/path"
        ));
        assert!(!is_valid_preview_origin(
            "https://user:pass@preview.example.test"
        ));
        assert!(!is_valid_preview_origin("javascript:alert(1)"));
    }

    #[test]
    fn preview_descriptor_round_trips_and_hides_unknown_fields() {
        let descriptor = PreviewDescriptor {
            project_id: ProjectId::parse(&uuid7()).expect("project"),
            study_id: Some(DesignStudyId::parse(&uuid7()).expect("study")),
            variant_id: Some(DesignVariantId::parse(&uuid7()).expect("variant")),
            artifact_id: Some(ArtifactId::parse(&uuid7()).expect("artifact")),
            role: Some(PreviewArtifactRole::Preview),
            state: PreviewArtifactState::Available,
            mime: Some("text/html".to_owned()),
            sha256: Some(Sha256Hash::parse(&format!("sha256:{}", "b".repeat(64))).expect("hash")),
            size_bytes: Some(42),
            preview_url: Some("/api/v1/design/variants/x/preview".to_owned()),
            artifacts: vec![],
            csp: PreviewCspMetadata::default(),
            headers: PreviewHeaderContract::default(),
            delivery: PreviewDeliveryMode::SandboxedIframeApiOrigin,
            preview_origin: None,
            live_preview: LivePreviewContract::disabled(),
            handoff_pending_rebuild: false,
            latest_rebuild: None,
        };
        let value = serde_json::to_value(&descriptor).expect("encode");
        let decoded: PreviewDescriptor = serde_json::from_value(value.clone()).expect("decode");
        assert_eq!(decoded, descriptor);
        let schema =
            serde_json::to_value(schemars::schema_for!(PreviewDescriptor)).expect("schema");
        assert!(schema["properties"]["csp"].is_object());
        assert!(schema["properties"]["live_preview"].is_object());
        assert!(value.get("preview_origin").is_none());
    }

    #[test]
    fn rebuild_request_is_strict_and_bounded() {
        let request: PreviewRebuildRequest = serde_json::from_value(json!({})).expect("empty");
        assert!(request.validate().is_ok());
        let request: PreviewRebuildRequest =
            serde_json::from_value(json!({"reason": "blob missing"})).expect("reason");
        assert!(request.validate().is_ok());
        assert!(serde_json::from_value::<PreviewRebuildRequest>(json!({"extra": true})).is_err());
        let too_long = PreviewRebuildRequest {
            expected_revision: None,
            reason: Some("x".repeat(MAX_PREVIEW_REBUILD_REASON_CHARS + 1)),
        };
        assert!(too_long.validate().is_err());
    }

    #[test]
    fn preview_rebuild_job_and_response_roundtrip() {
        let job = job_view();
        let value = serde_json::to_value(&job).expect("encode");
        let decoded: PreviewRebuildJobView = serde_json::from_value(value).expect("decode");
        assert_eq!(decoded, job);
        let response = PreviewRebuildResponse {
            job,
            replayed: false,
        };
        let decoded: PreviewRebuildResponse =
            serde_json::from_value(serde_json::to_value(&response).expect("response"))
                .expect("decode response");
        assert_eq!(decoded, response);
        let schema =
            serde_json::to_value(schemars::schema_for!(PreviewRebuildJobView)).expect("schema");
        assert!(schema["properties"]["state"].is_object());
        assert_eq!(
            PreviewRebuildJobId::parse("not-a-uuid").unwrap_err(),
            PreviewIdError
        );
    }
}
