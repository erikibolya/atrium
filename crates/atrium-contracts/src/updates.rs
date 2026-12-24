//! Additive wire contracts and pure policy rules for checkout sync jobs, stale builds and signed
//! worker updates (P3-09).
//!
//! The types in this module are shared by the server, worker and tests. Pure comparison,
//! signature-verification orchestration, drain/update state machines, ref rules and remote URL
//! validation live here so server and worker apply identical deterministic decisions without I/O
//! or host-environment dependence.
//!
//! # Trust model
//!
//! * Build/version/renderer comparisons never fabricate missing values. Unknown reported values
//!   are reported as `unknown`; when an expected value is configured, unknown reported values are
//!   treated as stale (fail closed) while remaining visibly `unknown` in typed status fields.
//! * Update manifests are verified against an injected [`UpdateSignatureVerifier`] and a configured
//!   set of [`TrustedUpdateKeys`]. Production configuration fails closed when no trusted key or
//!   verifier is available. The deterministic [`fixture_sign_manifest`] helper is **for tests and
//!   fixtures only**; it is not cryptography and must never be configured in production.
//! * Checkout sync only ever targets the configured non-protected default branch (`dev`), never
//!   `main`/`master`, never forces and never rewrites history.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::ids::{LeaseId, ProjectId, RunId, Sha256Hash, TaskId, WorkerId};
use crate::renderer::{RENDERER_PROTOCOL_VERSION, RendererAdapter, RendererRegistration};
use crate::time::Timestamp;
use crate::validation::{Validate, ValidationIssue, push_bounds, push_required_text};
use crate::worker::{WorkerDesiredState, WorkerRestartPolicy, WorkerUpdateCommandPayload};

/// Signed worker/platform update manifest schema version.
pub const UPDATE_MANIFEST_VERSION: u32 = 1;
/// First-party renderer adapters that every update bundle must contain in sync.
pub const FIRST_PARTY_RENDERERS: &[RendererAdapter] = &[
    RendererAdapter::StaticHtml,
    RendererAdapter::PlaywrightWeb,
    RendererAdapter::BlazorStatic,
];
/// Maximum accepted drain timeout for an update job (1 hour).
pub const MAX_DRAIN_TIMEOUT_MS: u64 = 3_600_000;
/// Maximum accepted artifact size in a manifest (1 GiB).
pub const MAX_UPDATE_ARTIFACT_BYTES: u64 = 1_073_741_824;
/// Maximum number of workers in one update schedule request.
pub const MAX_SCHEDULE_WORKERS: usize = 100;

/// Freshness/status of an evaluated build component.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Freshness {
    /// Reported value matches the configured expectation.
    Current,
    /// Reported value is known and differs from the expectation.
    Stale,
    /// Cannot be determined honestly (either side unknown/unconfigured); see `stale_*` flags.
    Unknown,
}

impl Freshness {
    /// Returns the stable lowercase wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Current => "current",
            Self::Stale => "stale",
            Self::Unknown => "unknown",
        }
    }

    /// Parses a persisted freshness label.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "current" => Some(Self::Current),
            "stale" => Some(Self::Stale),
            "unknown" => Some(Self::Unknown),
            _ => None,
        }
    }
}

/// Typed reason code explaining a stale build/renderer evaluation.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum StaleReasonCode {
    /// Reported build commit was missing/unknown/invalid while an expected commit is configured.
    BuildCommitUnknown,
    /// Reported build commit differs from the expected commit.
    BuildCommitMismatch,
    /// Reported worker version was missing/unknown/invalid while an expected version is configured.
    BuildVersionUnknown,
    /// Reported worker version differs from the expected version.
    BuildVersionMismatch,
    /// An expected renderer adapter is not advertised by the worker.
    RendererMissing,
    /// A renderer adapter version differs from the expected version.
    RendererVersionMismatch,
    /// A renderer adapter does not support a required protocol version.
    RendererProtocolMismatch,
}

/// One bounded stale reason (no secrets; versions/commits/adapters only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StaleReason {
    /// Stable reason code.
    pub code: StaleReasonCode,
    /// Optional component/adapter name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component: Option<String>,
    /// Optional expected value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    /// Optional reported/actual value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actual: Option<String>,
}

/// Configured platform expectation used for stale-build/renderer evaluation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlatformExpectation {
    /// Expected worker/platform version (semver). `None` when not configured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_version: Option<String>,
    /// Expected worker/platform build commit (full 40/64 hex). `None` when not configured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_commit: Option<String>,
    /// Expected first-party renderer adapter versions/protocol versions. Empty when not configured.
    #[serde(default)]
    pub expected_renderers: Vec<RendererRegistration>,
}

impl PlatformExpectation {
    /// False when no expectation field is configured (evaluation reports unknown, not stale).
    #[must_use]
    pub fn is_configured(&self) -> bool {
        self.expected_version.is_some()
            || self.expected_commit.is_some()
            || !self.expected_renderers.is_empty()
    }
}

/// Worker-reported build identity used for stale evaluation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkerBuildReport {
    /// Reported worker version (`unknown` allowed; never fabricated).
    pub version: String,
    /// Reported worker build commit (`unknown`/empty allowed; never fabricated).
    pub build_commit: String,
    /// Reported renderer adapters.
    #[serde(default)]
    pub renderers: Vec<RendererRegistration>,
}

/// Typed stale-build/stale-renderer evaluation.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StaleBuildEvaluation {
    /// Build identity freshness.
    pub build_status: Freshness,
    /// Renderer compatibility freshness.
    pub renderer_status: Freshness,
    /// True when the worker is definitely stale (including unknown reported values under a
    /// configured expectation).
    pub stale_build: bool,
    /// True when renderer adapters are missing/mismatched under a configured expectation.
    pub stale_renderer: bool,
    /// True when either build or renderer is stale; worker should report degraded.
    pub degraded: bool,
    /// False when the worker must not execute `design.render`.
    pub design_render_allowed: bool,
    /// Deterministic reason list.
    #[serde(default)]
    pub reasons: Vec<StaleReason>,
}

impl StaleBuildEvaluation {
    /// True when either build or renderer is stale.
    #[must_use]
    pub const fn is_stale(&self) -> bool {
        self.stale_build || self.stale_renderer
    }
}

/// Returns true when a reported commit should be treated as unknown.
#[must_use]
pub fn commit_is_unknown(value: &str) -> bool {
    let trimmed = value.trim();
    trimmed.is_empty() || trimmed.eq_ignore_ascii_case("unknown")
}

/// Returns true when `value` is a full lowercase/uppercase 40- or 64-character hex commit id.
#[must_use]
pub fn is_full_commit_oid(value: &str) -> bool {
    let trimmed = value.trim();
    (trimmed.len() == 40 || trimmed.len() == 64)
        && trimmed.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Result of comparing reported and expected values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueComparison {
    /// Values match.
    Match,
    /// Values are known and differ.
    Mismatch,
    /// At least one side is unknown/unparseable.
    Unknown,
}

impl ValueComparison {
    /// Returns the stable label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Match => "match",
            Self::Mismatch => "mismatch",
            Self::Unknown => "unknown",
        }
    }
}

/// Compares a reported build commit against an expected commit (prefix-aware, unknown-honest).
///
/// A short reported commit (7+ hex chars) matches when it is a prefix of the expected commit;
/// `unknown`/empty/invalid reported values yield [`ValueComparison::Unknown`] and are never
/// silently treated as matching.
#[must_use]
pub fn compare_build_commit(actual: &str, expected: &str) -> ValueComparison {
    let expected = expected.trim().to_ascii_lowercase();
    if expected.is_empty() || expected.eq_ignore_ascii_case("unknown") {
        return ValueComparison::Unknown;
    }
    if expected.len() < 7
        || expected.len() > 64
        || !expected.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return ValueComparison::Unknown;
    }
    if commit_is_unknown(actual) {
        return ValueComparison::Unknown;
    }
    let actual = actual.trim().to_ascii_lowercase();
    if actual.len() < 7 || actual.len() > 64 || !actual.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return ValueComparison::Unknown;
    }
    if actual == expected {
        return ValueComparison::Match;
    }
    if actual.len() < expected.len() && expected.starts_with(&actual) {
        return ValueComparison::Match;
    }
    if expected.len() < actual.len() && expected.len() >= 7 && actual.starts_with(&expected) {
        return ValueComparison::Match;
    }
    ValueComparison::Mismatch
}

/// Backwards-compatible stale-build boolean used by heartbeat/registration paths.
///
/// With no configured expected commit the worker is not stale. With a configured expected commit,
/// unknown/empty/invalid reported commits are stale (fail closed) while matching prefixes are
/// current.
#[must_use]
pub fn build_commit_is_stale(actual: &str, expected: Option<&str>) -> bool {
    let Some(expected) = expected.map(str::trim).filter(|value| !value.is_empty()) else {
        return false;
    };
    match compare_build_commit(actual, expected) {
        ValueComparison::Match => false,
        ValueComparison::Mismatch | ValueComparison::Unknown => true,
    }
}

/// Parsed semantic version (`major.minor.patch[-prerelease][+build]`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemVer {
    /// Major version.
    pub major: u64,
    /// Minor version.
    pub minor: u64,
    /// Patch version.
    pub patch: u64,
    /// Optional prerelease identifier.
    pub prerelease: Option<String>,
}

impl SemVer {
    /// Parses a strict semantic version (numeric major.minor.patch with optional suffix).
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.len() > 64 {
            return None;
        }
        let (without_build, _build) = trimmed
            .split_once('+')
            .map_or((trimmed, None), |(left, right)| (left, Some(right)));
        let (core, prerelease) = without_build
            .split_once('-')
            .map_or((without_build, None), |(left, right)| (left, Some(right)));
        let mut parts = core.split('.');
        let major = parts.next()?.parse::<u64>().ok()?;
        let minor = parts.next()?.parse::<u64>().ok()?;
        let patch = parts.next()?.parse::<u64>().ok()?;
        if parts.next().is_some() {
            return None;
        }
        if core.split('.').any(|part| {
            part.is_empty()
                || !part.bytes().all(|byte| byte.is_ascii_digit())
                || (part.len() > 1 && part.starts_with('0'))
        }) {
            return None;
        }
        if let Some(pre) = prerelease
            && (pre.is_empty()
                || pre.len() > 32
                || !pre
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'-'))
        {
            return None;
        }
        Some(Self {
            major,
            minor,
            patch,
            prerelease: prerelease.map(str::to_owned),
        })
    }
}

/// Compares reported version against expected version, treating unknown/invalid as unknown.
#[must_use]
pub fn compare_version(actual: &str, expected: &str) -> ValueComparison {
    let actual = actual.trim();
    if actual.is_empty() || actual.eq_ignore_ascii_case("unknown") {
        return ValueComparison::Unknown;
    }
    let (Some(actual), Some(expected)) = (SemVer::parse(actual), SemVer::parse(expected)) else {
        return ValueComparison::Unknown;
    };
    if actual == expected {
        ValueComparison::Match
    } else {
        ValueComparison::Mismatch
    }
}

/// Evaluates stale-build/stale-renderer status from a worker report and configured expectation.
///
/// Unknown reported values are never treated as current: when the corresponding expectation is
/// configured they make the component stale (fail closed) while reporting `Freshness::Unknown`.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn evaluate_stale_build(
    report: &WorkerBuildReport,
    expected: &PlatformExpectation,
) -> StaleBuildEvaluation {
    let mut reasons = Vec::new();
    let mut build_stale = false;
    let mut build_known_comparison = false;
    let mut build_status = Freshness::Unknown;

    if let Some(expected_version) = expected.expected_version.as_deref() {
        match compare_version(&report.version, expected_version) {
            ValueComparison::Match => {
                if expected.expected_commit.is_none() {
                    build_status = Freshness::Current;
                }
                build_known_comparison = true;
            }
            ValueComparison::Mismatch => {
                build_status = Freshness::Stale;
                build_stale = true;
                build_known_comparison = true;
                reasons.push(StaleReason {
                    code: StaleReasonCode::BuildVersionMismatch,
                    component: Some("worker".to_owned()),
                    expected: Some(expected_version.to_owned()),
                    actual: Some(bound_reason_value(&report.version)),
                });
            }
            ValueComparison::Unknown => {
                build_status = Freshness::Unknown;
                build_stale = true;
                reasons.push(StaleReason {
                    code: StaleReasonCode::BuildVersionUnknown,
                    component: Some("worker".to_owned()),
                    expected: Some(expected_version.to_owned()),
                    actual: Some(bound_reason_value(&report.version)),
                });
            }
        }
    }

    if let Some(expected_commit) = expected.expected_commit.as_deref() {
        match compare_build_commit(&report.build_commit, expected_commit) {
            ValueComparison::Match => {
                if !build_stale {
                    build_status = Freshness::Current;
                }
                build_known_comparison = true;
            }
            ValueComparison::Mismatch => {
                build_status = Freshness::Stale;
                build_stale = true;
                build_known_comparison = true;
                reasons.push(StaleReason {
                    code: StaleReasonCode::BuildCommitMismatch,
                    component: Some("worker".to_owned()),
                    expected: Some(bound_reason_value(expected_commit)),
                    actual: Some(bound_reason_value(&report.build_commit)),
                });
            }
            ValueComparison::Unknown => {
                build_status = Freshness::Unknown;
                build_stale = true;
                reasons.push(StaleReason {
                    code: StaleReasonCode::BuildCommitUnknown,
                    component: Some("worker".to_owned()),
                    expected: Some(bound_reason_value(expected_commit)),
                    actual: Some(bound_reason_value(&report.build_commit)),
                });
            }
        }
    }

    if !build_known_comparison && !build_stale {
        build_status = Freshness::Unknown;
    }

    let mut renderer_stale = false;
    let mut renderer_status = Freshness::Unknown;
    if !expected.expected_renderers.is_empty() {
        renderer_status = Freshness::Current;
        for expected_adapter in &expected.expected_renderers {
            let actual = report
                .renderers
                .iter()
                .find(|candidate| candidate.name == expected_adapter.name);
            let Some(actual) = actual else {
                renderer_status = Freshness::Stale;
                renderer_stale = true;
                reasons.push(StaleReason {
                    code: StaleReasonCode::RendererMissing,
                    component: Some(adapter_name(expected_adapter.name).to_owned()),
                    expected: Some(expected_adapter.adapter_version.clone()),
                    actual: None,
                });
                continue;
            };
            if actual.adapter_version.trim() != expected_adapter.adapter_version.trim() {
                renderer_status = Freshness::Stale;
                renderer_stale = true;
                reasons.push(StaleReason {
                    code: StaleReasonCode::RendererVersionMismatch,
                    component: Some(adapter_name(expected_adapter.name).to_owned()),
                    expected: Some(expected_adapter.adapter_version.clone()),
                    actual: Some(bound_reason_value(&actual.adapter_version)),
                });
            }
            for required_protocol in &expected_adapter.protocol_versions {
                if !actual.protocol_versions.contains(required_protocol) {
                    renderer_status = Freshness::Stale;
                    renderer_stale = true;
                    reasons.push(StaleReason {
                        code: StaleReasonCode::RendererProtocolMismatch,
                        component: Some(adapter_name(expected_adapter.name).to_owned()),
                        expected: Some(required_protocol.to_string()),
                        actual: Some(format!("{:?}", actual.protocol_versions)),
                    });
                }
            }
        }
    }

    let stale_build = build_stale;
    let degraded = stale_build || renderer_stale;
    StaleBuildEvaluation {
        build_status,
        renderer_status,
        stale_build,
        stale_renderer: renderer_stale,
        degraded,
        design_render_allowed: !degraded,
        reasons,
    }
}

fn bound_reason_value(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.len() <= 128 {
        trimmed.to_owned()
    } else {
        trimmed.chars().take(128).collect()
    }
}

fn adapter_name(adapter: RendererAdapter) -> &'static str {
    match adapter {
        RendererAdapter::StaticHtml => "static-html",
        RendererAdapter::PlaywrightWeb => "playwright-web",
        RendererAdapter::BlazorStatic => "blazor-static",
    }
}

/// Worker/platform update artifact entry for the worker itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateWorkerArtifact {
    /// Target worker version (semver).
    pub version: String,
    /// Target build commit (full 40/64 lowercase hex).
    pub commit: String,
    /// HTTPS artifact URL (no embedded credentials).
    pub artifact_url: String,
    /// SHA-256 content hash.
    pub sha256: Sha256Hash,
    /// Exact byte size.
    pub size_bytes: u64,
}

/// Renderer adapter bundle entry in an update manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateRendererArtifact {
    /// First-party adapter name.
    pub name: RendererAdapter,
    /// Adapter version.
    pub adapter_version: String,
    /// Supported renderer protocol versions.
    pub protocol_versions: Vec<u32>,
    /// HTTPS artifact URL (no embedded credentials).
    pub artifact_url: String,
    /// SHA-256 content hash.
    pub sha256: Sha256Hash,
    /// Exact byte size.
    pub size_bytes: u64,
}

/// Dependency bundle entry in an update manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateDependencyArtifact {
    /// Dependency bundle name (safe ASCII identifier).
    pub name: String,
    /// Dependency version.
    pub version: String,
    /// HTTPS artifact URL (no embedded credentials).
    pub artifact_url: String,
    /// SHA-256 content hash.
    pub sha256: Sha256Hash,
    /// Exact byte size.
    pub size_bytes: u64,
}

/// Signed update manifest: worker + first-party renderers + dependencies in sync.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateManifest {
    /// Manifest schema version (must be 1).
    pub manifest_version: u32,
    /// Opaque update identifier (1..=128 printable characters).
    pub update_id: String,
    /// Target worker version (semver).
    pub target_version: String,
    /// Target expected commit (full 40/64 lowercase hex).
    pub expected_commit: String,
    /// When the manifest was issued.
    pub issued_at: Timestamp,
    /// When the manifest expires (must be after `issued_at`).
    pub expires_at: Timestamp,
    /// Worker artifact entry.
    pub worker: UpdateWorkerArtifact,
    /// First-party renderer artifacts (must include all [`FIRST_PARTY_RENDERERS`] once each).
    pub renderers: Vec<UpdateRendererArtifact>,
    /// Dependency bundle artifacts (must be non-empty, unique names).
    pub dependencies: Vec<UpdateDependencyArtifact>,
    /// Restart policy (drain then restart).
    pub restart_policy: WorkerRestartPolicy,
    /// Bounded drain timeout before restart.
    pub drain_timeout_ms: u64,
}

impl Validate for UpdateManifest {
    #[allow(clippy::too_many_lines)]
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.manifest_version != UPDATE_MANIFEST_VERSION {
            issues.push(ValidationIssue::body(
                "/manifest_version",
                "invalid_enum",
                "Manifest version must be 1.",
            ));
        }
        validate_safe_token(&mut issues, "/update_id", &self.update_id, 128);
        if SemVer::parse(&self.target_version).is_none() {
            issues.push(ValidationIssue::body(
                "/target_version",
                "invalid_format",
                "Target version must be a semantic version.",
            ));
        }
        if !is_full_commit_oid(&self.expected_commit)
            || self.expected_commit != self.expected_commit.to_ascii_lowercase()
        {
            issues.push(ValidationIssue::body(
                "/expected_commit",
                "invalid_format",
                "Expected commit must be a full lowercase 40 or 64 hex commit id.",
            ));
        }
        if self.expires_at.unix_millis() <= self.issued_at.unix_millis() {
            issues.push(ValidationIssue::body(
                "/expires_at",
                "out_of_range",
                "expires_at must be after issued_at.",
            ));
        }
        validate_worker_artifact(&mut issues, "/worker", &self.worker);
        if self.worker.version.trim() != self.target_version.trim() {
            issues.push(ValidationIssue::body(
                "/worker/version",
                "invalid_value",
                "Worker artifact version must equal target_version.",
            ));
        }
        if self.worker.commit != self.expected_commit {
            issues.push(ValidationIssue::body(
                "/worker/commit",
                "invalid_value",
                "Worker artifact commit must equal expected_commit.",
            ));
        }
        let mut seen_renderers = BTreeSet::new();
        for (index, renderer) in self.renderers.iter().enumerate() {
            let path = format!("/renderers/{index}");
            if !seen_renderers.insert(adapter_name(renderer.name)) {
                issues.push(ValidationIssue::body(
                    format!("{path}/name"),
                    "duplicate",
                    "Renderer adapters must be unique.",
                ));
            }
            if renderer.adapter_version.trim().is_empty() || renderer.adapter_version.len() > 64 {
                issues.push(ValidationIssue::body(
                    format!("{path}/adapter_version"),
                    "invalid_format",
                    "Adapter version must be 1..=64 characters.",
                ));
            }
            if renderer.protocol_versions.is_empty() || renderer.protocol_versions.contains(&0) {
                issues.push(ValidationIssue::body(
                    format!("{path}/protocol_versions"),
                    "invalid_value",
                    "Protocol versions must be non-empty positive integers.",
                ));
            }
            if !renderer
                .protocol_versions
                .contains(&RENDERER_PROTOCOL_VERSION)
            {
                issues.push(ValidationIssue::body(
                    format!("{path}/protocol_versions"),
                    "invalid_value",
                    "Renderer bundle must support protocol version 1.",
                ));
            }
            validate_artifact_url(
                &mut issues,
                &format!("{path}/artifact_url"),
                &renderer.artifact_url,
            );
            validate_artifact_size(
                &mut issues,
                &format!("{path}/size_bytes"),
                renderer.size_bytes,
            );
        }
        for adapter in FIRST_PARTY_RENDERERS {
            if !seen_renderers.contains(adapter_name(*adapter)) {
                issues.push(ValidationIssue::body(
                    "/renderers",
                    "required",
                    "Manifest must include every first-party renderer adapter.",
                ));
            }
        }
        if self.dependencies.is_empty() {
            issues.push(ValidationIssue::body(
                "/dependencies",
                "required",
                "Manifest must list dependency bundle hashes.",
            ));
        }
        let mut seen_dependencies = BTreeSet::new();
        for (index, dependency) in self.dependencies.iter().enumerate() {
            let path = format!("/dependencies/{index}");
            if !is_safe_component_name(&dependency.name) {
                issues.push(ValidationIssue::body(
                    format!("{path}/name"),
                    "invalid_format",
                    "Dependency name must be a safe ASCII identifier.",
                ));
            }
            if !seen_dependencies.insert(dependency.name.clone()) {
                issues.push(ValidationIssue::body(
                    format!("{path}/name"),
                    "duplicate",
                    "Dependency names must be unique.",
                ));
            }
            if dependency.version.trim().is_empty() || dependency.version.len() > 64 {
                issues.push(ValidationIssue::body(
                    format!("{path}/version"),
                    "invalid_format",
                    "Dependency version must be 1..=64 characters.",
                ));
            }
            validate_artifact_url(
                &mut issues,
                &format!("{path}/artifact_url"),
                &dependency.artifact_url,
            );
            validate_artifact_size(
                &mut issues,
                &format!("{path}/size_bytes"),
                dependency.size_bytes,
            );
        }
        push_bounds(
            &mut issues,
            "/drain_timeout_ms",
            self.drain_timeout_ms,
            1,
            MAX_DRAIN_TIMEOUT_MS,
        );
        issues
    }
}

impl UpdateManifest {
    /// Returns the expected component hash map keyed by `worker`, `renderer:<adapter>` and
    /// `dependency:<name>`.
    #[must_use]
    pub fn component_hashes(&self) -> BTreeMap<String, String> {
        let mut map = BTreeMap::new();
        map.insert("worker".to_owned(), self.worker.sha256.as_str().to_owned());
        for renderer in &self.renderers {
            map.insert(
                format!("renderer:{}", adapter_name(renderer.name)),
                renderer.sha256.as_str().to_owned(),
            );
        }
        for dependency in &self.dependencies {
            map.insert(
                format!("dependency:{}", dependency.name),
                dependency.sha256.as_str().to_owned(),
            );
        }
        map
    }

    /// Returns a legacy `worker.update` command payload view of this manifest.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateVerificationFailure::Unsigned`] when `signature` is empty or
    /// [`UpdateVerificationFailure::ManifestInvalid`] when the manifest is invalid.
    pub fn to_update_command_payload(
        &self,
        signature: &str,
    ) -> Result<WorkerUpdateCommandPayload, UpdateVerificationFailure> {
        if signature.trim().is_empty() {
            return Err(UpdateVerificationFailure::Unsigned);
        }
        self.validate()
            .map_err(|_| UpdateVerificationFailure::ManifestInvalid)?;
        Ok(WorkerUpdateCommandPayload {
            target_version: self.target_version.clone(),
            expected_commit: self.expected_commit.clone(),
            artifact_url: self.worker.artifact_url.clone(),
            sha256: self.worker.sha256.clone(),
            signature: signature.to_owned(),
            restart_policy: self.restart_policy,
            drain_timeout_ms: self.drain_timeout_ms,
        })
    }
}

/// Signature envelope for a signed update manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SignedUpdateManifest {
    /// Identifier of the trusted signing key.
    pub signing_key_id: String,
    /// Signature over the canonical manifest bytes.
    pub signature: String,
    /// Signed manifest.
    pub manifest: UpdateManifest,
}

impl Validate for SignedUpdateManifest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        validate_safe_token(&mut issues, "/signing_key_id", &self.signing_key_id, 128);
        if self.signature.trim().is_empty() || self.signature.len() > 8192 {
            issues.push(ValidationIssue::body(
                "/signature",
                if self.signature.trim().is_empty() {
                    "required"
                } else {
                    "too_long"
                },
                "Signature must be 1..=8192 characters.",
            ));
        } else if self
            .signature
            .chars()
            .any(|character| character.is_control() || character.is_whitespace())
        {
            issues.push(ValidationIssue::body(
                "/signature",
                "invalid_format",
                "Signature must not contain whitespace or control characters.",
            ));
        }
        for mut issue in self.manifest.validation_issues() {
            issue.path = format!("/manifest{}", issue.path);
            issues.push(issue);
        }
        issues
    }
}

/// A configured trusted update signing key (public material only; never a secret).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TrustedUpdateKey {
    /// Stable key identifier referenced by signed manifests.
    pub key_id: String,
    /// Public verification key material.
    pub public_key: String,
}

/// Set of trusted update keys; empty means fail closed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TrustedUpdateKeys {
    /// Trusted keys.
    #[serde(default)]
    pub keys: Vec<TrustedUpdateKey>,
}

impl TrustedUpdateKeys {
    /// Creates a key set.
    #[must_use]
    pub fn new(keys: Vec<TrustedUpdateKey>) -> Self {
        Self { keys }
    }

    /// True when no trusted key is configured.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// Finds a trusted key by id.
    #[must_use]
    pub fn find(&self, key_id: &str) -> Option<&TrustedUpdateKey> {
        self.keys.iter().find(|key| key.key_id == key_id)
    }

    /// Validates key ids/public keys are non-empty and unique.
    #[must_use]
    pub fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        let mut seen = BTreeSet::new();
        for (index, key) in self.keys.iter().enumerate() {
            validate_safe_token(
                &mut issues,
                &format!("/keys/{index}/key_id"),
                &key.key_id,
                128,
            );
            if key.public_key.trim().is_empty() || key.public_key.len() > 4096 {
                issues.push(ValidationIssue::body(
                    format!("/keys/{index}/public_key"),
                    "invalid_format",
                    "Public key must be 1..=4096 characters.",
                ));
            }
            if !key.key_id.is_empty() && !seen.insert(key.key_id.as_str()) {
                issues.push(ValidationIssue::body(
                    format!("/keys/{index}/key_id"),
                    "duplicate",
                    "Trusted key ids must be unique.",
                ));
            }
        }
        issues
    }
}

/// Deterministic signature verifier extension point.
///
/// Production deployments must inject a real asymmetric verifier (for example Ed25519/RSA from
/// the release pipeline). The default/fail-closed implementation rejects everything.
pub trait UpdateSignatureVerifier: Send + Sync {
    /// Verifies `signature` over `message` with the trusted key.
    ///
    /// # Errors
    ///
    /// Returns a typed [`UpdateVerificationFailure`] when verification fails or no verifier is
    /// configured.
    fn verify(
        &self,
        key: &TrustedUpdateKey,
        message: &[u8],
        signature: &str,
    ) -> Result<(), UpdateVerificationFailure>;
}

/// Typed signature/manifest verification failure (fixed, secret-free messages).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UpdateVerificationFailure {
    /// No trusted signing key is configured; verification fails closed.
    NoTrustedKey,
    /// No production signature verifier is configured; verification fails closed.
    VerifierUnavailable,
    /// Manifest/signature is missing or unsigned.
    Unsigned,
    /// Signing key id is not in the trusted key set.
    UnknownSigningKey,
    /// Manifest failed structural validation.
    ManifestInvalid,
    /// Manifest is expired at the verification instant.
    ExpiredManifest,
    /// Manifest is not valid yet at the verification instant.
    NotYetValid,
    /// Cryptographic/fixture signature verification failed.
    InvalidSignature,
    /// Downloaded artifact bytes do not match the manifest hash.
    HashMismatch,
    /// Payload expected commit differs from the manifest/expected commit.
    ExpectedCommitMismatch,
    /// Payload target version differs from the manifest/expected version.
    TargetVersionMismatch,
    /// Command payload fields do not match the signed manifest.
    PayloadManifestMismatch,
    /// Staged renderer/dependency bundle hashes are missing or mismatched.
    BundleMismatch,
}

impl UpdateVerificationFailure {
    /// Stable machine code used in command errors/update job results.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::NoTrustedKey => "no_trusted_key",
            Self::VerifierUnavailable => "verifier_unavailable",
            Self::Unsigned => "unsigned_manifest",
            Self::UnknownSigningKey => "unknown_signing_key",
            Self::ManifestInvalid => "manifest_invalid",
            Self::ExpiredManifest => "manifest_expired",
            Self::NotYetValid => "manifest_not_yet_valid",
            Self::InvalidSignature => "invalid_signature",
            Self::HashMismatch => "hash_mismatch",
            Self::ExpectedCommitMismatch => "expected_commit_mismatch",
            Self::TargetVersionMismatch => "target_version_mismatch",
            Self::PayloadManifestMismatch => "payload_manifest_mismatch",
            Self::BundleMismatch => "renderer_bundle_mismatch",
        }
    }

    /// Fixed human-readable message (never includes manifest or signature bytes).
    #[must_use]
    pub const fn message(self) -> &'static str {
        match self {
            Self::NoTrustedKey => "No trusted update signing key is configured.",
            Self::VerifierUnavailable => "No update signature verifier is configured.",
            Self::Unsigned => "Update manifest is unsigned.",
            Self::UnknownSigningKey => "Update signing key is not trusted.",
            Self::ManifestInvalid => "Update manifest is invalid.",
            Self::ExpiredManifest => "Update manifest has expired.",
            Self::NotYetValid => "Update manifest is not yet valid.",
            Self::InvalidSignature => "Update manifest signature is invalid.",
            Self::HashMismatch => "Update artifact hash does not match the manifest.",
            Self::ExpectedCommitMismatch => {
                "Update expected commit does not match the signed manifest."
            }
            Self::TargetVersionMismatch => {
                "Update target version does not match the signed manifest."
            }
            Self::PayloadManifestMismatch => {
                "Update command payload does not match the signed manifest."
            }
            Self::BundleMismatch => "Update renderer/dependency bundle hashes do not match.",
        }
    }
}

impl fmt::Display for UpdateVerificationFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.code(), self.message())
    }
}

impl std::error::Error for UpdateVerificationFailure {}

/// Inputs for `verify_signed_update`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateVerificationRequest<'a> {
    /// Signed manifest.
    pub signed: &'a SignedUpdateManifest,
    /// Expected target version from the command/dispatch (must match manifest).
    pub expected_version: &'a str,
    /// Expected commit from the command/dispatch (must match manifest).
    pub expected_commit: &'a str,
    /// Artifact URL from the command/dispatch (must match manifest).
    pub payload_artifact_url: &'a str,
    /// Artifact hash from the command/dispatch (must match manifest).
    pub payload_sha256: &'a Sha256Hash,
    /// Hash computed over the downloaded artifact bytes (must match manifest).
    pub artifact_sha256: &'a Sha256Hash,
    /// Verification instant.
    pub now: Timestamp,
}

/// Successful verification result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedUpdate {
    /// Verified manifest.
    pub manifest: UpdateManifest,
}

/// Verifies a signed manifest, trusted key, signature, expiry, expected version/commit and hash.
///
/// # Errors
///
/// Returns a typed [`UpdateVerificationFailure`]; callers must perform no staging/install on
/// failure.
pub fn verify_signed_update(
    request: &UpdateVerificationRequest<'_>,
    keys: &TrustedUpdateKeys,
    verifier: &dyn UpdateSignatureVerifier,
) -> Result<VerifiedUpdate, UpdateVerificationFailure> {
    if keys.is_empty() {
        return Err(UpdateVerificationFailure::NoTrustedKey);
    }
    let signed = request.signed;
    if signed.signature.trim().is_empty() {
        return Err(UpdateVerificationFailure::Unsigned);
    }
    if signed.manifest.validate().is_err() {
        return Err(UpdateVerificationFailure::ManifestInvalid);
    }
    let key = keys
        .find(&signed.signing_key_id)
        .ok_or(UpdateVerificationFailure::UnknownSigningKey)?;
    let canonical = canonical_manifest_bytes(&signed.manifest)
        .map_err(|_| UpdateVerificationFailure::ManifestInvalid)?;
    verifier.verify(key, &canonical, &signed.signature)?;

    let now_ms = request.now.unix_millis();
    if now_ms < signed.manifest.issued_at.unix_millis() {
        return Err(UpdateVerificationFailure::NotYetValid);
    }
    if now_ms >= signed.manifest.expires_at.unix_millis() {
        return Err(UpdateVerificationFailure::ExpiredManifest);
    }
    if !semver_identity(request.expected_version, &signed.manifest.target_version)
        || signed.manifest.worker.version != signed.manifest.target_version
    {
        return Err(UpdateVerificationFailure::TargetVersionMismatch);
    }
    let expected_commit = request.expected_commit.trim().to_ascii_lowercase();
    if !is_full_commit_oid(&expected_commit)
        || expected_commit != signed.manifest.expected_commit
        || signed.manifest.worker.commit != signed.manifest.expected_commit
    {
        return Err(UpdateVerificationFailure::ExpectedCommitMismatch);
    }
    if request.payload_artifact_url != signed.manifest.worker.artifact_url
        || request.payload_sha256 != &signed.manifest.worker.sha256
    {
        return Err(UpdateVerificationFailure::PayloadManifestMismatch);
    }
    if request.artifact_sha256 != &signed.manifest.worker.sha256 {
        return Err(UpdateVerificationFailure::HashMismatch);
    }
    Ok(VerifiedUpdate {
        manifest: signed.manifest.clone(),
    })
}

/// Verifies that an existing `worker.update` command payload matches a signed manifest.
///
/// # Errors
///
/// Returns [`UpdateVerificationFailure::PayloadManifestMismatch`] when any field differs.
pub fn verify_update_payload_matches_manifest(
    manifest: &UpdateManifest,
    payload: &WorkerUpdateCommandPayload,
) -> Result<(), UpdateVerificationFailure> {
    if payload.target_version != manifest.target_version
        || !payload
            .expected_commit
            .trim()
            .eq_ignore_ascii_case(&manifest.expected_commit)
        || payload.artifact_url != manifest.worker.artifact_url
        || payload.sha256 != manifest.worker.sha256
        || payload.restart_policy != manifest.restart_policy
        || payload.drain_timeout_ms != manifest.drain_timeout_ms
    {
        return Err(UpdateVerificationFailure::PayloadManifestMismatch);
    }
    Ok(())
}

/// Verifies staged bundle component hashes against the manifest.
///
/// `actual_hashes` keys are `worker`, `renderer:<adapter>` and `dependency:<name>`, values are
/// `sha256:<64 hex>` digests computed from the staged/fetched bytes.
///
/// # Errors
///
/// Returns [`UpdateVerificationFailure::BundleMismatch`] when any component is missing or differs.
pub fn verify_staged_bundle_hashes(
    manifest: &UpdateManifest,
    actual_hashes: &BTreeMap<String, String>,
) -> Result<(), UpdateVerificationFailure> {
    for (component, expected_hash) in manifest.component_hashes() {
        let Some(actual) = actual_hashes.get(&component) else {
            return Err(UpdateVerificationFailure::BundleMismatch);
        };
        if actual != &expected_hash {
            return Err(UpdateVerificationFailure::BundleMismatch);
        }
    }
    Ok(())
}

fn semver_identity(left: &str, right: &str) -> bool {
    match (SemVer::parse(left), SemVer::parse(right)) {
        (Some(left), Some(right)) => left == right,
        _ => left.trim() == right.trim(),
    }
}

fn validate_worker_artifact(
    issues: &mut Vec<ValidationIssue>,
    path: &str,
    artifact: &UpdateWorkerArtifact,
) {
    if SemVer::parse(&artifact.version).is_none() {
        issues.push(ValidationIssue::body(
            format!("{path}/version"),
            "invalid_format",
            "Worker version must be a semantic version.",
        ));
    }
    if !is_full_commit_oid(&artifact.commit)
        || artifact.commit != artifact.commit.to_ascii_lowercase()
    {
        issues.push(ValidationIssue::body(
            format!("{path}/commit"),
            "invalid_format",
            "Worker commit must be a full lowercase 40 or 64 hex commit id.",
        ));
    }
    validate_artifact_url(
        issues,
        &format!("{path}/artifact_url"),
        &artifact.artifact_url,
    );
    validate_artifact_size(issues, &format!("{path}/size_bytes"), artifact.size_bytes);
}

fn validate_artifact_url(issues: &mut Vec<ValidationIssue>, path: &str, url: &str) {
    if url.is_empty() || url.len() > 2048 {
        issues.push(ValidationIssue::body(
            path,
            "invalid_format",
            "Artifact URL must be 1..=2048 characters.",
        ));
        return;
    }
    if url
        .chars()
        .any(|character| character.is_control() || character.is_whitespace())
    {
        issues.push(ValidationIssue::body(
            path,
            "invalid_format",
            "Artifact URL must not contain whitespace or control characters.",
        ));
        return;
    }
    let Some(rest) = url.strip_prefix("https://") else {
        issues.push(ValidationIssue::body(
            path,
            "invalid_format",
            "Artifact URL must use https://.",
        ));
        return;
    };
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() || authority.contains('@') {
        issues.push(ValidationIssue::body(
            path,
            "invalid_format",
            "Artifact URL must have a host and no embedded credentials.",
        ));
        return;
    }
    if url.contains('?') || url.contains('#') {
        issues.push(ValidationIssue::body(
            path,
            "invalid_format",
            "Artifact URL must not contain query string or fragment.",
        ));
    }
}

fn validate_artifact_size(issues: &mut Vec<ValidationIssue>, path: &str, size_bytes: u64) {
    if size_bytes == 0 || size_bytes > MAX_UPDATE_ARTIFACT_BYTES {
        issues.push(ValidationIssue::body(
            path,
            "out_of_range",
            "Artifact size must be between 1 and 1073741824 bytes.",
        ));
    }
}

fn validate_safe_token(
    issues: &mut Vec<ValidationIssue>,
    path: &str,
    value: &str,
    max_chars: usize,
) {
    push_required_text(issues, path, value, max_chars);
    if value.is_empty() {
        return;
    }
    if !value
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b':' | b'-'))
    {
        issues.push(ValidationIssue::body(
            path,
            "invalid_format",
            "Must contain only ASCII letters, digits, '.', '_', ':' or '-'.",
        ));
    }
}

fn is_safe_component_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_' | b'.')
        })
        && !value.starts_with('.')
}

/// Canonical JSON bytes used for manifest signing/verification (object keys sorted recursively).
///
/// # Errors
///
/// Returns a serialization error when the manifest cannot be encoded.
pub fn canonical_manifest_bytes(manifest: &UpdateManifest) -> Result<Vec<u8>, serde_json::Error> {
    let value = serde_json::to_value(manifest)?;
    let sorted = canonicalize_json(value);
    serde_json::to_vec(&sorted)
}

fn canonicalize_json(value: serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => {
            let mut entries: Vec<(String, serde_json::Value)> = map.into_iter().collect();
            entries.sort_by(|left, right| left.0.cmp(&right.0));
            let mut sorted = serde_json::Map::new();
            for (key, child) in entries {
                sorted.insert(key, canonicalize_json(child));
            }
            serde_json::Value::Object(sorted)
        }
        serde_json::Value::Array(items) => {
            serde_json::Value::Array(items.into_iter().map(canonicalize_json).collect())
        }
        other => other,
    }
}

fn fixture_mix(mut hash: u64, bytes: &[u8]) -> u64 {
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn fixture_digest(key_id: &str, public_key: &str, message: &[u8]) -> String {
    let seeds = [
        0xcbf2_9ce4_8422_2325_u64,
        0x9e37_79b9_7f4a_7c15_u64,
        0xd1b5_4a32_d192_ed03_u64,
        0x94d0_49bb_1331_11eb_u64,
    ];
    let mut output = String::with_capacity(64);
    for (index, seed) in seeds.into_iter().enumerate() {
        let mut hash = fixture_mix(
            seed ^ (index as u64).wrapping_mul(0x1000_0000_01b3),
            key_id.as_bytes(),
        );
        hash = fixture_mix(hash, b"|");
        hash = fixture_mix(hash, public_key.as_bytes());
        hash = fixture_mix(hash, b"|");
        hash = fixture_mix(hash, message);
        let _ = fmt::Write::write_fmt(&mut output, format_args!("{hash:016x}"));
    }
    output
}

/// Deterministic **fixture-only** signature over a manifest (`fixture:v1:<64 hex>`).
///
/// This is not cryptographic and is only for tests/fixtures with fixture keys.
///
/// # Errors
///
/// Returns [`UpdateVerificationFailure::ManifestInvalid`] when canonical encoding fails.
pub fn fixture_sign_manifest(
    key: &TrustedUpdateKey,
    manifest: &UpdateManifest,
) -> Result<String, UpdateVerificationFailure> {
    let bytes = canonical_manifest_bytes(manifest)
        .map_err(|_| UpdateVerificationFailure::ManifestInvalid)?;
    let digest = fixture_digest(&key.key_id, &key.public_key, &bytes);
    Ok(format!("fixture:v1:{digest}"))
}

/// Verifies a deterministic fixture-only signature (tests/fixtures only; not cryptography).
///
/// # Errors
///
/// Returns [`UpdateVerificationFailure::InvalidSignature`] when the signature does not match.
pub fn verify_fixture_signature(
    key: &TrustedUpdateKey,
    message: &[u8],
    signature: &str,
) -> Result<(), UpdateVerificationFailure> {
    let Some(digest) = signature.strip_prefix("fixture:v1:") else {
        return Err(UpdateVerificationFailure::InvalidSignature);
    };
    if digest.len() != 64 || !digest.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(UpdateVerificationFailure::InvalidSignature);
    }
    let expected = fixture_digest(&key.key_id, &key.public_key, message);
    if digest.eq_ignore_ascii_case(&expected) {
        Ok(())
    } else {
        Err(UpdateVerificationFailure::InvalidSignature)
    }
}

/// Update job lifecycle state.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum UpdateJobStatus {
    /// Admin scheduled the update; worker has not verified it yet.
    Requested,
    /// Worker verified signature/hash/commit/manifest.
    Verified,
    /// Worker is draining active leases before install.
    Draining,
    /// New bundle was installed/swapped atomically.
    Installed,
    /// Worker requested restart into the new build.
    Restarted,
    /// Update failed before or during the flow; old build remains intact when pre-swap.
    Failed,
}

impl UpdateJobStatus {
    /// Stable wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Requested => "requested",
            Self::Verified => "verified",
            Self::Draining => "draining",
            Self::Installed => "installed",
            Self::Restarted => "restarted",
            Self::Failed => "failed",
        }
    }

    /// Parses a persisted status.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "requested" => Some(Self::Requested),
            "verified" => Some(Self::Verified),
            "draining" => Some(Self::Draining),
            "installed" => Some(Self::Installed),
            "restarted" => Some(Self::Restarted),
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }

    /// True for terminal states.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Restarted | Self::Failed)
    }

    /// True when a worker still needs to complete this job (not terminal).
    #[must_use]
    pub const fn is_active(self) -> bool {
        !self.is_terminal()
    }

    /// Applies a typed transition; same-state reports are idempotent no-ops.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateStateError`] for invalid transitions.
    pub const fn transition(self, to: Self) -> Result<Self, UpdateStateError> {
        if matches!(
            (self, to),
            (Self::Requested, Self::Requested)
                | (Self::Verified, Self::Verified)
                | (Self::Draining, Self::Draining)
                | (Self::Installed, Self::Installed)
                | (Self::Restarted, Self::Restarted)
                | (Self::Failed, Self::Failed)
        ) {
            return Ok(to);
        }
        let allowed = matches!(
            (self, to),
            (Self::Requested, Self::Verified | Self::Failed)
                | (Self::Verified, Self::Draining | Self::Failed)
                | (Self::Draining, Self::Installed | Self::Failed)
                | (Self::Installed, Self::Restarted | Self::Failed)
        );
        if allowed {
            Ok(to)
        } else {
            Err(UpdateStateError { from: self, to })
        }
    }
}

/// Invalid update job state transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpdateStateError {
    /// Current state.
    pub from: UpdateJobStatus,
    /// Requested state.
    pub to: UpdateJobStatus,
}

impl fmt::Display for UpdateStateError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "invalid update job transition: {} -> {}",
            self.from.as_str(),
            self.to.as_str()
        )
    }
}

impl std::error::Error for UpdateStateError {}

/// Checkout sync job lifecycle state.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CheckoutSyncStatus {
    /// Durable outbox row waiting for a worker claim.
    Queued,
    /// Claimed/running by a worker lease.
    Running,
    /// Reviewed commit is present on the configured remote branch.
    Succeeded,
    /// Failed after bounded retries or non-retryable infrastructure failure.
    Failed,
    /// Not applicable (for example no remote configured).
    Skipped,
    /// Requires human attention (diverged/non-fast-forward/conflict/unsafe config).
    NeedsAttention,
}

impl CheckoutSyncStatus {
    /// Stable wire/DB name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Skipped => "skipped",
            Self::NeedsAttention => "needs_attention",
        }
    }

    /// Parses a persisted status.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "queued" => Some(Self::Queued),
            "running" => Some(Self::Running),
            "succeeded" => Some(Self::Succeeded),
            "failed" => Some(Self::Failed),
            "skipped" => Some(Self::Skipped),
            "needs_attention" => Some(Self::NeedsAttention),
            _ => None,
        }
    }

    /// True for terminal states.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Succeeded | Self::Failed | Self::Skipped | Self::NeedsAttention
        )
    }

    /// Validates a lifecycle transition (same-state idempotent no-op allowed).
    ///
    /// # Errors
    ///
    /// Returns an error string for invalid transitions.
    pub const fn transition(self, to: Self) -> Result<Self, &'static str> {
        if matches!(
            (self, to),
            (Self::Queued, Self::Queued)
                | (Self::Running, Self::Running)
                | (Self::Succeeded, Self::Succeeded)
                | (Self::Failed, Self::Failed)
                | (Self::Skipped, Self::Skipped)
                | (Self::NeedsAttention, Self::NeedsAttention)
        ) {
            return Ok(to);
        }
        if matches!(
            (self, to),
            (Self::Queued, Self::Running | Self::Skipped | Self::Failed)
                | (
                    Self::Running,
                    Self::Succeeded
                        | Self::Skipped
                        | Self::Failed
                        | Self::NeedsAttention
                        | Self::Queued
                )
                | (Self::Failed, Self::Queued)
        ) {
            Ok(to)
        } else {
            Err("invalid checkout sync transition")
        }
    }
}

/// Checkout sync failure classification.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SyncFailureClass {
    /// Infrastructure-shaped failure: never consumes task attempts; bounded retry allowed.
    Infrastructure,
    /// Needs human attention (diverged/non-fast-forward/conflict/unsafe config); no retry.
    NeedsAttention,
    /// Skipped/not applicable (no remote configured).
    Skipped,
}

impl SyncFailureClass {
    /// Stable wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Infrastructure => "infrastructure",
            Self::NeedsAttention => "needs_attention",
            Self::Skipped => "skipped",
        }
    }

    /// Parses a wire value.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "infrastructure" => Some(Self::Infrastructure),
            "needs_attention" => Some(Self::NeedsAttention),
            "skipped" => Some(Self::Skipped),
            _ => None,
        }
    }
}

/// Classifies a checkout sync error code and retryability deterministically.
#[must_use]
pub fn classify_sync_failure(error_code: &str, retryable: bool) -> (SyncFailureClass, bool) {
    match error_code {
        "no_remote_configured" | "not_applicable" => (SyncFailureClass::Skipped, false),
        "protected_branch"
        | "invalid_branch"
        | "branch_not_allowed"
        | "unsafe_remote_url"
        | "embedded_credentials"
        | "local_remote_not_allowed"
        | "unsafe_scheme"
        | "remote_config_error"
        | "remote_diverged"
        | "non_fast_forward"
        | "merge_conflict"
        | "local_commit_mismatch"
        | "remote_changed" => (SyncFailureClass::NeedsAttention, false),
        _ if retryable => (SyncFailureClass::Infrastructure, true),
        _ => (SyncFailureClass::Infrastructure, false),
    }
}

/// Remote URL validation policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RemoteUrlPolicy {
    /// Explicitly allow local filesystem remotes/bare paths (tests/local deployments only).
    pub allow_local: bool,
}

/// Remote URL validation failure (never embeds the URL or credentials).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteUrlError {
    /// URL is empty or malformed.
    InvalidFormat,
    /// URL is missing/unsupported scheme.
    UnsafeScheme,
    /// URL contains embedded credentials/userinfo.
    EmbeddedCredentials,
    /// Local/file remotes are not allowed by policy.
    LocalRemoteNotAllowed,
}

impl RemoteUrlError {
    /// Stable error code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::InvalidFormat => "remote_config_error",
            Self::UnsafeScheme => "unsafe_remote_url",
            Self::EmbeddedCredentials => "embedded_credentials",
            Self::LocalRemoteNotAllowed => "local_remote_not_allowed",
        }
    }

    /// Fixed safe message.
    #[must_use]
    pub const fn message(self) -> &'static str {
        match self {
            Self::InvalidFormat => "Remote URL is malformed.",
            Self::UnsafeScheme => "Remote URL scheme is not allowed.",
            Self::EmbeddedCredentials => "Remote URL must not contain embedded credentials.",
            Self::LocalRemoteNotAllowed => "Local remote URLs are not allowed.",
        }
    }
}

/// Validates a configured git remote URL against the allowlist (https/ssh only, no credentials).
///
/// # Errors
///
/// Returns [`RemoteUrlError`] for malformed, unsafe, credential-bearing or disallowed local URLs.
pub fn validate_remote_url(url: &str, policy: RemoteUrlPolicy) -> Result<(), RemoteUrlError> {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 {
        return Err(RemoteUrlError::InvalidFormat);
    }
    if trimmed.starts_with('-')
        || trimmed
            .chars()
            .any(|character| character.is_control() || character.is_whitespace())
    {
        return Err(RemoteUrlError::InvalidFormat);
    }
    if trimmed.contains("::") || trimmed.contains('\0') {
        return Err(RemoteUrlError::InvalidFormat);
    }
    if trimmed.starts_with("file://") {
        if policy.allow_local {
            return Ok(());
        }
        return Err(RemoteUrlError::LocalRemoteNotAllowed);
    }
    let is_windows_abs = trimmed.len() >= 3
        && trimmed.as_bytes()[0].is_ascii_alphabetic()
        && trimmed.as_bytes()[1] == b':'
        && matches!(trimmed.as_bytes()[2], b'/' | b'\\');
    if trimmed.starts_with('/')
        || trimmed.starts_with("./")
        || trimmed.starts_with("../")
        || is_windows_abs
    {
        if policy.allow_local {
            return Ok(());
        }
        return Err(RemoteUrlError::LocalRemoteNotAllowed);
    }
    let Some((scheme, rest)) = trimmed.split_once("://") else {
        // SCP-like `user@host:path` has embedded userinfo; reject rather than guessing credentials
        // or accepting option-like/relative paths.
        if trimmed.contains('@') {
            return Err(RemoteUrlError::EmbeddedCredentials);
        }
        return Err(RemoteUrlError::InvalidFormat);
    };
    let scheme = scheme.to_ascii_lowercase();
    if !matches!(scheme.as_str(), "https" | "ssh") {
        return Err(RemoteUrlError::UnsafeScheme);
    }
    if rest.is_empty() || rest.contains('?') || rest.contains('#') {
        return Err(RemoteUrlError::InvalidFormat);
    }
    let authority_end = rest.find('/').unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() {
        return Err(RemoteUrlError::InvalidFormat);
    }
    // SSH remotes may carry a non-secret login username (`ssh://git@host:2222/org/repo.git`).
    // Passwords/tokens in userinfo (`user:secret@`), multiple `@` segments and HTTPS userinfo
    // remain rejected as embedded credentials. A bare SCP-like `user@host:path` form is still
    // rejected above before scheme parsing.
    let host_port = if let Some((userinfo, host_port)) = authority.split_once('@') {
        if scheme != "ssh" || host_port.contains('@') {
            return Err(RemoteUrlError::EmbeddedCredentials);
        }
        if userinfo.is_empty() || userinfo.contains(':') {
            return Err(RemoteUrlError::EmbeddedCredentials);
        }
        if userinfo.len() > 64
            || !userinfo
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
            || userinfo.starts_with('-')
        {
            return Err(RemoteUrlError::InvalidFormat);
        }
        host_port
    } else {
        authority
    };
    if scheme == "ssh" {
        let host = if let Some((host, port)) = host_port.split_once(':') {
            if !matches!(port.parse::<u16>(), Ok(1..=65535)) {
                return Err(RemoteUrlError::InvalidFormat);
            }
            host
        } else {
            host_port
        };
        if host.is_empty() || host.contains(':') || host.starts_with('-') || host.ends_with('-') {
            return Err(RemoteUrlError::InvalidFormat);
        }
    } else if host_port.is_empty() || host_port.starts_with('-') || host_port.ends_with('-') {
        return Err(RemoteUrlError::InvalidFormat);
    }
    Ok(())
}

/// Sync branch validation error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncBranchError {
    /// Target branch is `main`/`master` (protected).
    ProtectedBranch,
    /// Branch name is malformed or not a safe git ref.
    InvalidBranch,
    /// Branch differs from the configured project default branch.
    BranchNotAllowed,
}

impl SyncBranchError {
    /// Stable error code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::ProtectedBranch => "protected_branch",
            Self::InvalidBranch => "invalid_branch",
            Self::BranchNotAllowed => "branch_not_allowed",
        }
    }

    /// Fixed safe message.
    #[must_use]
    pub const fn message(self) -> &'static str {
        match self {
            Self::ProtectedBranch => "Checkout sync must never target main or master.",
            Self::InvalidBranch => "Checkout sync target branch is not a valid git branch name.",
            Self::BranchNotAllowed => {
                "Checkout sync target branch must equal the configured project default branch."
            }
        }
    }
}

/// Returns true when `branch` is `main` or `master` (case-insensitive, with/without refs prefix).
#[must_use]
pub fn is_protected_sync_branch(branch: &str) -> bool {
    let short = branch.strip_prefix("refs/heads/").unwrap_or(branch);
    short.eq_ignore_ascii_case("main") || short.eq_ignore_ascii_case("master")
}

/// Validates a git branch name for checkout sync and enforces the non-protected allowlist.
///
/// # Errors
///
/// Returns [`SyncBranchError`] for protected, malformed or non-default target branches.
pub fn validate_sync_branch(branch: &str, expected_default: &str) -> Result<(), SyncBranchError> {
    if is_protected_sync_branch(branch) || is_protected_sync_branch(expected_default) {
        return Err(SyncBranchError::ProtectedBranch);
    }
    let valid_branch = |value: &str| -> bool {
        !value.is_empty()
            && value.len() <= 200
            && value != "@"
            && !value.starts_with('-')
            && !value.starts_with('/')
            && !value.ends_with('/')
            && !value.ends_with('.')
            && !value.contains("..")
            && !value.contains("@{")
            && !value.contains("//")
            && !value.contains('\0')
            && value.chars().all(|character| {
                !character.is_control()
                    && !character.is_whitespace()
                    && !matches!(
                        character,
                        '~' | '^' | ':' | '?' | '*' | '[' | '\\' | '\u{7f}'
                    )
            })
            && value.split('/').all(|component| {
                !component.is_empty()
                    && !component.starts_with('.')
                    && !component.ends_with('.')
                    && !component.to_ascii_lowercase().ends_with(".lock")
            })
    };
    if !valid_branch(branch) || !valid_branch(expected_default) {
        return Err(SyncBranchError::InvalidBranch);
    }
    if branch != expected_default {
        return Err(SyncBranchError::BranchNotAllowed);
    }
    Ok(())
}

/// Pure ref-sync decision for pushing reviewed commits to a remote branch without force.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefSyncDecision {
    /// Remote head already equals the reviewed commit; no push needed.
    UpToDate,
    /// Remote branch already contains the reviewed commit; no push needed.
    AlreadyPresent,
    /// Remote branch does not exist; create it with a non-force push of the exact commit.
    CreateBranch,
    /// Remote head is an ancestor of the reviewed commit; fast-forward push allowed.
    FastForward,
    /// Remote head diverged (not an ancestor and does not contain the commit); reject.
    Diverged,
}

impl RefSyncDecision {
    /// True when the worker should perform a non-force git push.
    #[must_use]
    pub const fn requires_push(self) -> bool {
        matches!(self, Self::CreateBranch | Self::FastForward)
    }

    /// True when the outcome is an idempotent success without modifying the remote.
    #[must_use]
    pub const fn is_idempotent_success(self) -> bool {
        matches!(self, Self::UpToDate | Self::AlreadyPresent)
    }

    /// True when the remote branch diverged and needs human attention.
    #[must_use]
    pub const fn is_diverged(self) -> bool {
        matches!(self, Self::Diverged)
    }
}

/// Pure ref rules for a reviewed-commit push.
///
/// `remote_contains_target` and `remote_is_ancestor_of_target` must be computed from git
/// ancestry checks; this function applies the non-force/fast-forward policy.
///
/// # Errors
///
/// Returns `(code, message)` for invalid commits, force requests or diverged remote heads.
pub fn evaluate_ref_sync(
    target_branch: &str,
    expected_default_branch: &str,
    force_requested: bool,
    target_commit: &str,
    remote_head: Option<&str>,
    remote_contains_target: bool,
    remote_is_ancestor_of_target: bool,
) -> Result<RefSyncDecision, (&'static str, &'static str)> {
    validate_sync_branch(target_branch, expected_default_branch)
        .map_err(|error| (error.code(), error.message()))?;
    if force_requested {
        return Err((
            "non_fast_forward",
            "Force pushes are never allowed for checkout sync.",
        ));
    }
    let target = target_commit.trim().to_ascii_lowercase();
    if !is_full_commit_oid(&target) {
        return Err((
            "local_commit_mismatch",
            "Reviewed target commit must be a full commit id.",
        ));
    }
    let Some(remote) = remote_head else {
        return Ok(RefSyncDecision::CreateBranch);
    };
    let remote = remote.trim().to_ascii_lowercase();
    if !is_full_commit_oid(&remote) {
        return Err((
            "remote_config_error",
            "Remote branch head is not a valid commit id.",
        ));
    }
    if remote == target {
        return Ok(RefSyncDecision::UpToDate);
    }
    if remote_contains_target {
        return Ok(RefSyncDecision::AlreadyPresent);
    }
    if remote_is_ancestor_of_target {
        return Ok(RefSyncDecision::FastForward);
    }
    Ok(RefSyncDecision::Diverged)
}

/// Validates an idempotency key header/value (1..=200 printable characters, no controls).
#[must_use]
pub fn idempotency_key_issue(value: &str) -> Option<ValidationIssue> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Some(ValidationIssue::header(
            "/Idempotency-Key",
            "required",
            "Idempotency-Key must not be empty.",
        ));
    }
    if value.chars().count() > 200 {
        return Some(ValidationIssue::header(
            "/Idempotency-Key",
            "too_long",
            "Idempotency-Key must be at most 200 characters.",
        ));
    }
    if value.chars().any(char::is_control) {
        return Some(ValidationIssue::header(
            "/Idempotency-Key",
            "invalid_format",
            "Idempotency-Key must not contain control characters.",
        ));
    }
    None
}

/// Deterministic durable checkout-sync idempotency key keyed by project/run/merge commit.
#[must_use]
pub fn checkout_sync_idempotency_key(
    project_id: ProjectId,
    run_id: RunId,
    merge_commit: &str,
) -> String {
    format!(
        "checkout_sync:{}:{}:{}",
        project_id.as_uuid(),
        run_id.as_uuid(),
        merge_commit.trim().to_ascii_lowercase()
    )
}

/// Deterministic durable update-job idempotency key per worker/update/version/commit.
#[must_use]
pub fn update_job_idempotency_key(worker_id: WorkerId, manifest: &UpdateManifest) -> String {
    format!(
        "worker_update:{}:{}:{}:{}",
        worker_id.as_uuid(),
        manifest.update_id,
        manifest.target_version,
        &manifest.expected_commit[..manifest.expected_commit.len().min(12)]
    )
}

/// Admin request to schedule a platform update for one or more workers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScheduleUpdateRequest {
    /// Workers to update (1..=100 unique non-revoked workers).
    pub worker_ids: Vec<WorkerId>,
    /// Signed update manifest.
    pub signed_manifest: SignedUpdateManifest,
}

impl Validate for ScheduleUpdateRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_bounds(
            &mut issues,
            "/worker_ids",
            self.worker_ids.len() as u64,
            1,
            MAX_SCHEDULE_WORKERS as u64,
        );
        let mut seen = BTreeSet::new();
        for (index, worker_id) in self.worker_ids.iter().enumerate() {
            if !seen.insert(worker_id.as_uuid()) {
                issues.push(ValidationIssue::body(
                    format!("/worker_ids/{index}"),
                    "duplicate",
                    "Worker ids must be unique.",
                ));
            }
        }
        for mut issue in self.signed_manifest.validation_issues() {
            issue.path = format!("/signed_manifest{}", issue.path);
            issues.push(issue);
        }
        issues
    }
}

/// Wire view of an update job (safe fields; no lease credentials).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UpdateJobView {
    /// Update job UUID string.
    pub job_id: String,
    /// Target worker.
    pub worker_id: WorkerId,
    /// Current state.
    pub status: UpdateJobStatus,
    /// Target version.
    pub target_version: String,
    /// Target expected commit.
    pub expected_commit: String,
    /// Worker artifact URL.
    pub artifact_url: String,
    /// Worker artifact hash.
    pub sha256: Sha256Hash,
    /// Signing key id.
    pub signing_key_id: String,
    /// Restart policy.
    pub restart_policy: WorkerRestartPolicy,
    /// Drain timeout.
    pub drain_timeout_ms: u64,
    /// Number of claim attempts.
    pub attempt: u32,
    /// Signing manifest.
    pub manifest: UpdateManifest,
    /// Creating account when scheduled via API.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requested_by: Option<String>,
    /// Installed version after install.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installed_version: Option<String>,
    /// Whether active leases were drained.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drained: Option<bool>,
    /// Whether restart was requested/scheduled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restart_scheduled: Option<bool>,
    /// Typed error code when failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error_code: Option<String>,
    /// Bounded error message when failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error_message: Option<String>,
    /// Drain deadline once draining.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drain_deadline_at: Option<Timestamp>,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
    /// Terminal timestamp when restarted/failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<Timestamp>,
}

/// Response for scheduling updates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ScheduleUpdateResponse {
    /// Created or idempotently replayed update jobs.
    pub jobs: Vec<UpdateJobView>,
}

/// Response for listing update jobs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UpdateJobListResponse {
    /// Update jobs newest-first.
    pub items: Vec<UpdateJobView>,
}

/// Worker claim request for a pending update job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkerUpdateClaimRequest {
    /// Bound worker id (must match the agent token binding).
    pub worker_id: WorkerId,
}

impl Validate for WorkerUpdateClaimRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        Vec::new()
    }
}

/// Worker dispatch payload for an update job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerUpdateJobDispatch {
    /// Update job UUID string.
    pub job_id: String,
    /// Current job state.
    pub status: UpdateJobStatus,
    /// Delivery attempt.
    pub attempt: u32,
    /// Legacy `worker.update` command payload derived from the signed manifest.
    pub payload: WorkerUpdateCommandPayload,
    /// Signed manifest with worker/renderer/dependency hashes.
    pub signed_manifest: SignedUpdateManifest,
}

/// Worker claim response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerUpdateJobResponse {
    /// Claimed/replayed update job.
    pub job: WorkerUpdateJobDispatch,
}

/// Worker report of a typed update lifecycle transition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkerUpdateStateReport {
    /// Bound worker id.
    pub worker_id: WorkerId,
    /// Reported state (`verified|draining|installed|restarted|failed`).
    pub status: UpdateJobStatus,
    /// Installed version when installed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installed_version: Option<String>,
    /// Whether active leases were drained.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drained: Option<bool>,
    /// Whether restart was scheduled/requested.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restart_scheduled: Option<bool>,
    /// Typed failure code when failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    /// Bounded failure message when failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
}

impl Validate for WorkerUpdateStateReport {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.status == UpdateJobStatus::Requested {
            issues.push(ValidationIssue::body(
                "/status",
                "invalid_enum",
                "Workers cannot report the requested state.",
            ));
        }
        if let Some(version) = self.installed_version.as_deref()
            && (version.trim().is_empty() || version.len() > 64)
        {
            issues.push(ValidationIssue::body(
                "/installed_version",
                "invalid_format",
                "Installed version must be 1..=64 characters.",
            ));
        }
        if let Some(code) = self.error_code.as_deref() {
            validate_safe_token(&mut issues, "/error_code", code, 128);
        }
        if let Some(message) = self.error_message.as_deref()
            && message.len() > 1000
        {
            issues.push(ValidationIssue::body(
                "/error_message",
                "too_long",
                "Error message must be at most 1000 characters.",
            ));
        }
        issues
    }
}

/// Response for worker update state report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerUpdateStateResponse {
    /// Updated job view.
    pub job: UpdateJobView,
}

/// Wire view of a checkout sync job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CheckoutSyncJobView {
    /// Job UUID string.
    pub job_id: String,
    /// Owning project.
    pub project_id: ProjectId,
    /// Optional task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// Optional run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<RunId>,
    /// Worker that last claimed/attempted the job.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_id: Option<WorkerId>,
    /// Target branch (always the project default branch, never main/master).
    pub target_branch: String,
    /// Reviewed commit to push.
    pub target_commit: String,
    /// Status.
    pub status: CheckoutSyncStatus,
    /// Attempts spent.
    pub attempt: u32,
    /// Maximum attempts.
    pub max_attempts: u32,
    /// Next eligible claim time when queued.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_attempt_at: Option<Timestamp>,
    /// Remote ref evidence on success.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_ref: Option<String>,
    /// Remote head evidence on success/attempt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_head: Option<String>,
    /// Last typed error code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error_code: Option<String>,
    /// Last bounded error message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error_message: Option<String>,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
    /// Terminal timestamp when finished.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<Timestamp>,
}

/// Response for listing checkout sync jobs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CheckoutSyncJobListResponse {
    /// Jobs newest-first.
    pub items: Vec<CheckoutSyncJobView>,
}

/// Worker claim request for checkout sync jobs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkerCheckoutSyncClaimRequest {
    /// Bound worker id.
    pub worker_id: WorkerId,
}

impl Validate for WorkerCheckoutSyncClaimRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        Vec::new()
    }
}

/// Worker dispatch payload for a checkout sync job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerCheckoutSyncJobDispatch {
    /// Job UUID string.
    pub job_id: String,
    /// Idempotency key for the push side effect.
    pub idempotency_key: String,
    /// Owning project.
    pub project_id: ProjectId,
    /// Optional task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// Optional run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<RunId>,
    /// Target branch (non-protected default branch only).
    pub target_branch: String,
    /// Exact reviewed commit to sync.
    pub target_commit: String,
    /// Lease id UUID string.
    pub lease_id: String,
    /// Opaque lease credential (never log).
    pub lease_token: String,
    /// Lease expiry.
    pub lease_expires_at: Timestamp,
    /// Attempt number.
    pub attempt: u32,
}

/// Worker claim response for checkout sync.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerCheckoutSyncClaimResponse {
    /// Claimed sync job.
    pub job: WorkerCheckoutSyncJobDispatch,
}

/// Terminal result status for checkout sync.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CheckoutSyncResultStatus {
    /// Sync succeeded/idempotent.
    Succeeded,
    /// Sync failed (classification carried in fields).
    Failed,
    /// Sync skipped (no remote configured).
    Skipped,
}

/// Worker result submission for a checkout sync job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkerCheckoutSyncResultRequest {
    /// Bound worker id.
    pub worker_id: WorkerId,
    /// Lease id.
    pub lease_id: LeaseId,
    /// Lease credential.
    pub lease_token: String,
    /// Terminal result status.
    pub status: CheckoutSyncResultStatus,
    /// Remote ref evidence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_ref: Option<String>,
    /// Remote head evidence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_head: Option<String>,
    /// Typed error code for failure/skip.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    /// Bounded safe error message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
    /// Failure classification when failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub classification: Option<SyncFailureClass>,
    /// Whether the failure is safe to retry on the infrastructure budget.
    #[serde(default)]
    pub retryable: bool,
}

impl Validate for WorkerCheckoutSyncResultRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.lease_token.is_empty() || self.lease_token.len() > 512 {
            issues.push(ValidationIssue::body(
                "/lease_token",
                "invalid_format",
                "Lease token must be 1..=512 characters.",
            ));
        }
        if let Some(head) = self.remote_head.as_deref()
            && !is_full_commit_oid(head)
        {
            issues.push(ValidationIssue::body(
                "/remote_head",
                "invalid_format",
                "Remote head must be a full 40 or 64 hex commit id.",
            ));
        }
        if let Some(reference) = self.remote_ref.as_deref()
            && (!reference.starts_with("refs/heads/")
                || reference.len() > 256
                || reference.chars().any(char::is_control))
        {
            issues.push(ValidationIssue::body(
                "/remote_ref",
                "invalid_format",
                "Remote ref must be a refs/heads/... reference.",
            ));
        }
        if let Some(code) = self.error_code.as_deref() {
            validate_safe_token(&mut issues, "/error_code", code, 128);
        }
        if let Some(message) = self.error_message.as_deref()
            && message.len() > 1000
        {
            issues.push(ValidationIssue::body(
                "/error_message",
                "too_long",
                "Error message must be at most 1000 characters.",
            ));
        }
        if self.status == CheckoutSyncResultStatus::Succeeded && self.remote_head.is_none() {
            issues.push(ValidationIssue::body(
                "/remote_head",
                "required",
                "Succeeded sync results must report the verified remote head.",
            ));
        }
        if self.status == CheckoutSyncResultStatus::Failed && self.error_code.is_none() {
            issues.push(ValidationIssue::body(
                "/error_code",
                "required",
                "Failed sync results must report a typed error code.",
            ));
        }
        issues
    }
}

/// Response for checkout sync result submission.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerCheckoutSyncResultResponse {
    /// Job UUID string.
    pub job_id: String,
    /// Resulting status.
    pub status: CheckoutSyncStatus,
    /// True when this was an idempotent replay.
    #[serde(default)]
    pub replayed: bool,
    /// Updated job view.
    pub job: CheckoutSyncJobView,
}

/// Worker build freshness view for Ops/P3-08 metrics.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerStaleBuildView {
    /// Worker id.
    pub worker_id: WorkerId,
    /// Worker display name.
    pub name: String,
    /// Reported worker version.
    pub reported_version: String,
    /// Reported build commit.
    pub reported_build_commit: String,
    /// Build freshness.
    pub build_status: Freshness,
    /// Renderer freshness.
    pub renderer_status: Freshness,
    /// Stale build flag.
    pub stale_build: bool,
    /// Stale renderer flag.
    pub stale_renderer: bool,
    /// Degraded flag (either stale).
    pub degraded: bool,
    /// Whether `design.render` may run.
    pub design_render_allowed: bool,
    /// Typed reasons.
    #[serde(default)]
    pub reasons: Vec<StaleReason>,
    /// When evaluated.
    pub evaluated_at: Timestamp,
}

/// Ops stale-build snapshot exposed for P3-08 metrics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StaleBuildSnapshot {
    /// Consumer timestamp.
    pub server_time: Timestamp,
    /// Configured expected version, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_version: Option<String>,
    /// Configured expected commit, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_commit: Option<String>,
    /// Configured expected renderers.
    #[serde(default)]
    pub expected_renderers: Vec<RendererRegistration>,
    /// Per-worker evaluation views.
    pub workers: Vec<WorkerStaleBuildView>,
}

/// Pure heartbeat desired-state decision input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DesiredStateInput {
    /// External supervisor drain/pause state (P3-01), if any.
    pub external: Option<WorkerDesiredState>,
    /// Active update job state for this worker, if any.
    pub active_update: Option<UpdateJobStatus>,
    /// True when an update is draining and its drain deadline has elapsed.
    pub drain_deadline_elapsed: bool,
}

/// Result of pure desired-state resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DesiredStateDecision {
    /// Desired state returned to heartbeat/registration.
    pub desired_state: WorkerDesiredState,
    /// True when the heartbeat `cancel_requested` list should include active leases.
    pub cancel_active_leases: bool,
}

/// Resolves heartbeat `desired_state` from update/drain state.
#[must_use]
pub const fn resolve_desired_state(input: DesiredStateInput) -> DesiredStateDecision {
    match input.active_update {
        Some(
            UpdateJobStatus::Requested
            | UpdateJobStatus::Verified
            | UpdateJobStatus::Draining
            | UpdateJobStatus::Installed,
        ) => DesiredStateDecision {
            desired_state: WorkerDesiredState::Update,
            cancel_active_leases: matches!(input.active_update, Some(UpdateJobStatus::Draining))
                && input.drain_deadline_elapsed,
        },
        Some(UpdateJobStatus::Restarted | UpdateJobStatus::Failed) | None => match input.external {
            Some(WorkerDesiredState::Drain) => DesiredStateDecision {
                desired_state: WorkerDesiredState::Drain,
                cancel_active_leases: false,
            },
            Some(WorkerDesiredState::Pause) => DesiredStateDecision {
                desired_state: WorkerDesiredState::Pause,
                cancel_active_leases: false,
            },
            Some(WorkerDesiredState::Update) => DesiredStateDecision {
                desired_state: WorkerDesiredState::Update,
                cancel_active_leases: false,
            },
            Some(WorkerDesiredState::Run) | None => DesiredStateDecision {
                desired_state: WorkerDesiredState::Run,
                cancel_active_leases: false,
            },
        },
    }
}

/// Pure drain decision state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrainDecision {
    /// Keep waiting for active commands to finish.
    Wait,
    /// No active commands remain (or deadline passed and cancellation requested); proceed.
    Proceed,
    /// Drain timeout elapsed with active commands still running; fail/stop update.
    TimedOut,
}

/// Evaluates drain progress with an explicit clock.
///
/// When `cancel_active` is true, active commands are cancelled at the deadline and the update
/// proceeds after cancellation; otherwise the timeout fails the drain safely.
#[must_use]
pub const fn evaluate_drain(
    active_commands: u32,
    now_ms: u64,
    deadline_ms: u64,
    cancel_active: bool,
) -> DrainDecision {
    if active_commands == 0 {
        return DrainDecision::Proceed;
    }
    if now_ms >= deadline_ms {
        if cancel_active {
            DrainDecision::Proceed
        } else {
            DrainDecision::TimedOut
        }
    } else {
        DrainDecision::Wait
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(millis: i64) -> Timestamp {
        Timestamp::from_unix_millis(millis).expect("timestamp")
    }

    fn hash(byte: char) -> Sha256Hash {
        Sha256Hash::parse(&format!("sha256:{}", byte.to_string().repeat(64))).expect("hash")
    }

    fn fixture_renderers() -> Vec<RendererRegistration> {
        vec![
            RendererRegistration {
                name: RendererAdapter::StaticHtml,
                adapter_version: "0.2.0".to_owned(),
                protocol_versions: vec![1],
            },
            RendererRegistration {
                name: RendererAdapter::PlaywrightWeb,
                adapter_version: "0.2.0".to_owned(),
                protocol_versions: vec![1],
            },
            RendererRegistration {
                name: RendererAdapter::BlazorStatic,
                adapter_version: "0.2.0".to_owned(),
                protocol_versions: vec![1],
            },
        ]
    }

    fn fixture_manifest() -> UpdateManifest {
        UpdateManifest {
            manifest_version: UPDATE_MANIFEST_VERSION,
            update_id: "upd-0193b7a2-fixture".to_owned(),
            target_version: "0.2.0".to_owned(),
            expected_commit: "a".repeat(40),
            issued_at: ts(1_800_000_000_000),
            expires_at: ts(1_800_000_600_000),
            worker: UpdateWorkerArtifact {
                version: "0.2.0".to_owned(),
                commit: "a".repeat(40),
                artifact_url: "https://updates.atrium.invalid/worker-0.2.0.bin".to_owned(),
                sha256: hash('1'),
                size_bytes: 12,
            },
            renderers: vec![
                UpdateRendererArtifact {
                    name: RendererAdapter::StaticHtml,
                    adapter_version: "0.2.0".to_owned(),
                    protocol_versions: vec![1],
                    artifact_url: "https://updates.atrium.invalid/static-html.bin".to_owned(),
                    sha256: hash('2'),
                    size_bytes: 10,
                },
                UpdateRendererArtifact {
                    name: RendererAdapter::PlaywrightWeb,
                    adapter_version: "0.2.0".to_owned(),
                    protocol_versions: vec![1],
                    artifact_url: "https://updates.atrium.invalid/playwright-web.bin".to_owned(),
                    sha256: hash('3'),
                    size_bytes: 11,
                },
                UpdateRendererArtifact {
                    name: RendererAdapter::BlazorStatic,
                    adapter_version: "0.2.0".to_owned(),
                    protocol_versions: vec![1],
                    artifact_url: "https://updates.atrium.invalid/blazor-static.bin".to_owned(),
                    sha256: hash('4'),
                    size_bytes: 13,
                },
            ],
            dependencies: vec![UpdateDependencyArtifact {
                name: "runtime-deps".to_owned(),
                version: "2026.12".to_owned(),
                artifact_url: "https://updates.atrium.invalid/deps.bin".to_owned(),
                sha256: hash('5'),
                size_bytes: 14,
            }],
            restart_policy: WorkerRestartPolicy::DrainThenRestart,
            drain_timeout_ms: 60_000,
        }
    }

    fn fixture_verifier() -> impl UpdateSignatureVerifier {
        struct Fixture;
        impl UpdateSignatureVerifier for Fixture {
            fn verify(
                &self,
                key: &TrustedUpdateKey,
                message: &[u8],
                signature: &str,
            ) -> Result<(), UpdateVerificationFailure> {
                verify_fixture_signature(key, message, signature)
            }
        }
        Fixture
    }

    fn key() -> TrustedUpdateKey {
        TrustedUpdateKey {
            key_id: "fixture-key-1".to_owned(),
            public_key: "TEST_FIXTURE_PUBLIC_KEY_NOT_A_SECRET".to_owned(),
        }
    }

    #[test]
    fn version_and_commit_comparison_unknown_is_honest() {
        assert_eq!(compare_version("0.2.0", "0.2.0"), ValueComparison::Match);
        assert_eq!(compare_version("0.2.0", "0.2.1"), ValueComparison::Mismatch);
        assert_eq!(
            compare_version("unknown", "0.2.0"),
            ValueComparison::Unknown
        );
        assert_eq!(compare_version("", "0.2.0"), ValueComparison::Unknown);
        assert_eq!(
            compare_version("not-semver", "0.2.0"),
            ValueComparison::Unknown
        );

        let expected = "a".repeat(40);
        assert_eq!(
            compare_build_commit("aaaaaaa", &expected),
            ValueComparison::Match
        );
        assert_eq!(
            compare_build_commit(&"a".repeat(40), &expected),
            ValueComparison::Match
        );
        assert_eq!(
            compare_build_commit(&"b".repeat(40), &expected),
            ValueComparison::Mismatch
        );
        assert_eq!(
            compare_build_commit("unknown", &expected),
            ValueComparison::Unknown
        );
        assert!(build_commit_is_stale("unknown", Some(&expected)));
        assert!(!build_commit_is_stale("unknown", None));
    }

    #[test]
    fn stale_evaluation_handles_unknown_and_renderer_mismatch() {
        let expected = PlatformExpectation {
            expected_version: Some("0.2.0".to_owned()),
            expected_commit: Some("a".repeat(40)),
            expected_renderers: fixture_renderers(),
        };
        let report = WorkerBuildReport {
            version: "0.2.0".to_owned(),
            build_commit: "a".repeat(40),
            renderers: fixture_renderers(),
        };
        let ok = evaluate_stale_build(&report, &expected);
        assert_eq!(ok.build_status, Freshness::Current);
        assert_eq!(ok.renderer_status, Freshness::Current);
        assert!(!ok.degraded);
        assert!(ok.design_render_allowed);

        let unknown_report = WorkerBuildReport {
            version: "0.2.0".to_owned(),
            build_commit: "unknown".to_owned(),
            renderers: fixture_renderers(),
        };
        let unknown = evaluate_stale_build(&unknown_report, &expected);
        assert_eq!(unknown.build_status, Freshness::Unknown);
        assert!(unknown.stale_build);
        assert!(unknown.degraded);
        assert!(!unknown.design_render_allowed);
        assert!(
            unknown
                .reasons
                .iter()
                .any(|reason| reason.code == StaleReasonCode::BuildCommitUnknown)
        );

        let mut stale_renderers = fixture_renderers();
        stale_renderers[1].adapter_version = "0.1.0".to_owned();
        let renderer_report = WorkerBuildReport {
            version: "0.2.0".to_owned(),
            build_commit: "a".repeat(40),
            renderers: stale_renderers,
        };
        let stale = evaluate_stale_build(&renderer_report, &expected);
        assert_eq!(stale.build_status, Freshness::Current);
        assert_eq!(stale.renderer_status, Freshness::Stale);
        assert!(stale.stale_renderer);
        assert!(!stale.stale_build);
        assert!(!stale.design_render_allowed);
        assert!(
            stale
                .reasons
                .iter()
                .any(|reason| reason.code == StaleReasonCode::RendererVersionMismatch)
        );

        let unconfigured = evaluate_stale_build(&report, &PlatformExpectation::default());
        assert_eq!(unconfigured.build_status, Freshness::Unknown);
        assert_eq!(unconfigured.renderer_status, Freshness::Unknown);
        assert!(!unconfigured.stale_build);
        assert!(unconfigured.design_render_allowed);
    }

    #[test]
    fn manifest_fixture_roundtrip_and_validation() {
        let manifest = fixture_manifest();
        assert!(manifest.validate().is_ok());
        let signed = SignedUpdateManifest {
            signing_key_id: key().key_id,
            signature: fixture_sign_manifest(&key(), &manifest).expect("sign"),
            manifest,
        };
        assert!(signed.validate().is_ok());
        let json = serde_json::to_value(&signed).expect("json");
        let parsed: SignedUpdateManifest = serde_json::from_value(json).expect("parse");
        assert_eq!(parsed, signed);

        let mut bad = parsed.clone();
        bad.manifest.renderers.pop();
        let issues = bad.manifest.validate().expect_err("missing renderer");
        assert!(issues.iter().any(|issue| issue.path == "/renderers"));
        let mut value = serde_json::to_value(&parsed).expect("json");
        value["unknown_field"] = serde_json::json!(true);
        assert!(serde_json::from_value::<SignedUpdateManifest>(value).is_err());
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn signed_update_accept_reject_vectors() {
        let manifest = fixture_manifest();
        let signing_key = key();
        let signed = SignedUpdateManifest {
            signing_key_id: signing_key.key_id.clone(),
            signature: fixture_sign_manifest(&signing_key, &manifest).expect("sign"),
            manifest: manifest.clone(),
        };
        let keys = TrustedUpdateKeys::new(vec![signing_key.clone()]);
        let verifier = fixture_verifier();
        let digest = manifest.worker.sha256.clone();
        let request = UpdateVerificationRequest {
            signed: &signed,
            expected_version: "0.2.0",
            expected_commit: &"a".repeat(40),
            payload_artifact_url: &manifest.worker.artifact_url,
            payload_sha256: &digest,
            artifact_sha256: &digest,
            now: ts(1_800_000_100_000),
        };
        assert!(verify_signed_update(&request, &keys, &verifier).is_ok());

        // No trusted key configured -> fail closed.
        assert_eq!(
            verify_signed_update(&request, &TrustedUpdateKeys::default(), &verifier)
                .expect_err("no key"),
            UpdateVerificationFailure::NoTrustedKey
        );
        // Unsigned.
        let unsigned = SignedUpdateManifest {
            signature: String::new(),
            ..signed.clone()
        };
        let unsigned_req = UpdateVerificationRequest {
            signed: &unsigned,
            ..request.clone()
        };
        assert_eq!(
            verify_signed_update(&unsigned_req, &keys, &verifier).expect_err("unsigned"),
            UpdateVerificationFailure::Unsigned
        );
        // Wrong key id.
        let wrong_key = TrustedUpdateKey {
            key_id: "other-key".to_owned(),
            public_key: "TEST_FIXTURE_OTHER_PUBLIC_KEY".to_owned(),
        };
        let wrong_keys = TrustedUpdateKeys::new(vec![wrong_key]);
        assert_eq!(
            verify_signed_update(&request, &wrong_keys, &verifier).expect_err("wrong key"),
            UpdateVerificationFailure::UnknownSigningKey
        );
        // Wrong signature for trusted key.
        let wrong_signature = SignedUpdateManifest {
            signing_key_id: signing_key.key_id.clone(),
            signature: "fixture:v1:".to_owned() + &"0".repeat(64),
            manifest: manifest.clone(),
        };
        let wrong_sig_req = UpdateVerificationRequest {
            signed: &wrong_signature,
            ..request.clone()
        };
        assert_eq!(
            verify_signed_update(&wrong_sig_req, &keys, &verifier).expect_err("bad sig"),
            UpdateVerificationFailure::InvalidSignature
        );
        // Wrong hash.
        let other_hash = hash('9');
        let bad_hash_req = UpdateVerificationRequest {
            artifact_sha256: &other_hash,
            ..request.clone()
        };
        assert_eq!(
            verify_signed_update(&bad_hash_req, &keys, &verifier).expect_err("hash"),
            UpdateVerificationFailure::HashMismatch
        );
        // Wrong expected commit.
        let bad_commit_req = UpdateVerificationRequest {
            expected_commit: &"b".repeat(40),
            ..request.clone()
        };
        assert_eq!(
            verify_signed_update(&bad_commit_req, &keys, &verifier).expect_err("commit"),
            UpdateVerificationFailure::ExpectedCommitMismatch
        );
        // Wrong version.
        let bad_version_req = UpdateVerificationRequest {
            expected_version: "0.3.0",
            ..request.clone()
        };
        assert_eq!(
            verify_signed_update(&bad_version_req, &keys, &verifier).expect_err("version"),
            UpdateVerificationFailure::TargetVersionMismatch
        );
        // Expired manifest.
        let expired_req = UpdateVerificationRequest {
            now: ts(1_800_000_600_000),
            ..request.clone()
        };
        assert_eq!(
            verify_signed_update(&expired_req, &keys, &verifier).expect_err("expired"),
            UpdateVerificationFailure::ExpiredManifest
        );
        // Staged component bundle mismatch.
        let mut hashes = manifest.component_hashes();
        hashes.insert("worker".to_owned(), hash('9').as_str().to_owned());
        assert_eq!(
            verify_staged_bundle_hashes(&manifest, &hashes).expect_err("bundle"),
            UpdateVerificationFailure::BundleMismatch
        );
        hashes.insert(
            "worker".to_owned(),
            manifest.worker.sha256.as_str().to_owned(),
        );
        assert!(verify_staged_bundle_hashes(&manifest, &hashes).is_ok());
    }

    #[test]
    fn update_state_machine_enforces_typed_transitions_and_replay() {
        use UpdateJobStatus::{Draining, Failed, Installed, Requested, Restarted, Verified};
        assert_eq!(Requested.transition(Verified).unwrap(), Verified);
        assert_eq!(Verified.transition(Draining).unwrap(), Draining);
        assert_eq!(Draining.transition(Installed).unwrap(), Installed);
        assert_eq!(Installed.transition(Restarted).unwrap(), Restarted);
        assert_eq!(Requested.transition(Requested).unwrap(), Requested);
        assert!(Draining.transition(Failed).is_ok());
        assert!(Draining.transition(Verified).is_err());
        assert!(Restarted.transition(Installed).is_err());
        assert!(Failed.transition(Restarted).is_err());

        assert!(
            CheckoutSyncStatus::Queued
                .transition(CheckoutSyncStatus::Running)
                .is_ok()
        );
        assert!(
            CheckoutSyncStatus::Running
                .transition(CheckoutSyncStatus::Succeeded)
                .is_ok()
        );
        assert!(
            CheckoutSyncStatus::Running
                .transition(CheckoutSyncStatus::NeedsAttention)
                .is_ok()
        );
        assert!(
            CheckoutSyncStatus::NeedsAttention
                .transition(CheckoutSyncStatus::Queued)
                .is_err()
        );
    }

    #[test]
    fn remote_url_and_branch_allowlists_reject_unsafe_targets() {
        let prod = RemoteUrlPolicy { allow_local: false };
        assert!(validate_remote_url("https://git.example.invalid/org/repo.git", prod).is_ok());
        assert!(validate_remote_url("ssh://git.example.invalid/org/repo.git", prod).is_ok());
        // Regression AT-S16: SSH login usernames and explicit ports are valid without credentials.
        assert!(
            validate_remote_url("ssh://git@git.example.org:2222/atrium/repo.git", prod).is_ok()
        );
        assert!(validate_remote_url("ssh://deploy@git.example.invalid/org/repo.git", prod).is_ok());
        assert_eq!(
            validate_remote_url(
                "ssh://git:TEST_SECRET@git.example.org:2222/org/repo.git",
                prod
            ),
            Err(RemoteUrlError::EmbeddedCredentials)
        );
        assert_eq!(
            validate_remote_url("ssh://git:@git.example.invalid/org/repo.git", prod),
            Err(RemoteUrlError::EmbeddedCredentials)
        );
        assert_eq!(
            validate_remote_url("ssh://git@git.example.invalid:notaport/org/repo.git", prod),
            Err(RemoteUrlError::InvalidFormat)
        );
        assert_eq!(
            validate_remote_url("ssh://git@git.example.invalid:70000/org/repo.git", prod),
            Err(RemoteUrlError::InvalidFormat)
        );
        assert_eq!(
            validate_remote_url("ssh://-bad@git.example.invalid/org/repo.git", prod),
            Err(RemoteUrlError::InvalidFormat)
        );
        assert_eq!(
            validate_remote_url("ssh://git@host@evil.example.invalid/org/repo.git", prod),
            Err(RemoteUrlError::EmbeddedCredentials)
        );
        assert_eq!(
            validate_remote_url("https://git@git.example.org/org/repo.git", prod),
            Err(RemoteUrlError::EmbeddedCredentials)
        );
        assert_eq!(
            validate_remote_url(
                "https://user:TEST_SECRET@git.example.invalid/repo.git",
                prod
            ),
            Err(RemoteUrlError::EmbeddedCredentials)
        );
        assert_eq!(
            validate_remote_url("https://TEST_TOKEN@git.example.invalid/repo.git", prod),
            Err(RemoteUrlError::EmbeddedCredentials)
        );
        assert_eq!(
            validate_remote_url("git@example.invalid:org/repo.git", prod),
            Err(RemoteUrlError::EmbeddedCredentials)
        );
        assert_eq!(
            validate_remote_url("http://git.example.invalid/repo.git", prod),
            Err(RemoteUrlError::UnsafeScheme)
        );
        assert_eq!(
            validate_remote_url("file:///tmp/repo.git", prod),
            Err(RemoteUrlError::LocalRemoteNotAllowed)
        );
        assert_eq!(
            validate_remote_url("/tmp/repo.git", prod),
            Err(RemoteUrlError::LocalRemoteNotAllowed)
        );
        assert_eq!(
            validate_remote_url("ext::sh -c echo", prod),
            Err(RemoteUrlError::InvalidFormat)
        );
        assert_eq!(
            validate_remote_url("-u/tmp/x", prod),
            Err(RemoteUrlError::InvalidFormat)
        );
        let local = RemoteUrlPolicy { allow_local: true };
        assert!(validate_remote_url("/tmp/repo.git", local).is_ok());

        assert!(validate_sync_branch("dev", "dev").is_ok());
        for bad in ["main", "master", "MAIN", "refs/heads/master"] {
            assert_eq!(
                validate_sync_branch(bad, "dev"),
                Err(SyncBranchError::ProtectedBranch),
                "{bad}"
            );
        }
        assert_eq!(
            validate_sync_branch("feature/login", "dev"),
            Err(SyncBranchError::BranchNotAllowed)
        );
        assert_eq!(
            validate_sync_branch("dev..x", "dev"),
            Err(SyncBranchError::InvalidBranch)
        );
    }

    #[test]
    fn ref_rules_are_non_force_fast_forward_only() {
        let target = "a".repeat(40);
        let remote = "b".repeat(40);
        assert_eq!(
            evaluate_ref_sync("dev", "dev", false, &target, None, false, false).unwrap(),
            RefSyncDecision::CreateBranch
        );
        assert_eq!(
            evaluate_ref_sync("dev", "dev", false, &target, Some(&target), false, false).unwrap(),
            RefSyncDecision::UpToDate
        );
        assert_eq!(
            evaluate_ref_sync("dev", "dev", false, &target, Some(&remote), true, false).unwrap(),
            RefSyncDecision::AlreadyPresent
        );
        assert_eq!(
            evaluate_ref_sync("dev", "dev", false, &target, Some(&remote), false, true).unwrap(),
            RefSyncDecision::FastForward
        );
        assert_eq!(
            evaluate_ref_sync("dev", "dev", false, &target, Some(&remote), false, false).unwrap(),
            RefSyncDecision::Diverged
        );
        assert_eq!(
            evaluate_ref_sync("dev", "dev", true, &target, Some(&remote), false, true)
                .unwrap_err()
                .0,
            "non_fast_forward"
        );
        assert_eq!(
            evaluate_ref_sync("main", "dev", false, &target, None, false, false)
                .unwrap_err()
                .0,
            "protected_branch"
        );
        let (class, retryable) = classify_sync_failure("remote_diverged", true);
        assert_eq!(class, SyncFailureClass::NeedsAttention);
        assert!(!retryable);
        let (class, retryable) = classify_sync_failure("no_remote_configured", false);
        assert_eq!(class, SyncFailureClass::Skipped);
        assert!(!retryable);
        let (class, retryable) = classify_sync_failure("push_failed", true);
        assert_eq!(class, SyncFailureClass::Infrastructure);
        assert!(retryable);
    }

    #[test]
    fn drain_and_desired_state_decisions_are_clock_driven() {
        assert_eq!(evaluate_drain(1, 100, 200, false), DrainDecision::Wait);
        assert_eq!(evaluate_drain(1, 200, 200, false), DrainDecision::TimedOut);
        assert_eq!(evaluate_drain(1, 200, 200, true), DrainDecision::Proceed);
        assert_eq!(evaluate_drain(0, 999, 200, false), DrainDecision::Proceed);

        let update = resolve_desired_state(DesiredStateInput {
            external: Some(WorkerDesiredState::Pause),
            active_update: Some(UpdateJobStatus::Verified),
            drain_deadline_elapsed: false,
        });
        assert_eq!(update.desired_state, WorkerDesiredState::Update);
        let draining = resolve_desired_state(DesiredStateInput {
            external: None,
            active_update: Some(UpdateJobStatus::Draining),
            drain_deadline_elapsed: true,
        });
        assert_eq!(draining.desired_state, WorkerDesiredState::Update);
        assert!(draining.cancel_active_leases);
        let done = resolve_desired_state(DesiredStateInput {
            external: Some(WorkerDesiredState::Drain),
            active_update: Some(UpdateJobStatus::Restarted),
            drain_deadline_elapsed: true,
        });
        assert_eq!(done.desired_state, WorkerDesiredState::Drain);
        assert!(!done.cancel_active_leases);
    }

    #[test]
    fn deterministic_idempotency_keys_and_validation() {
        let project = ProjectId::from_uuid(
            uuid::Uuid::parse_str("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00").expect("uuid"),
        );
        let run = RunId::from_uuid(
            uuid::Uuid::parse_str("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e04").expect("uuid"),
        );
        let commit = "a".repeat(40);
        let key1 = checkout_sync_idempotency_key(project, run, &commit);
        let key2 = checkout_sync_idempotency_key(project, run, &commit.to_ascii_uppercase());
        assert_eq!(key1, key2);
        assert!(key1.len() <= 300);
        let manifest = fixture_manifest();
        let worker = WorkerId::from_uuid(
            uuid::Uuid::parse_str("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e0d").expect("uuid"),
        );
        assert_eq!(
            update_job_idempotency_key(worker, &manifest),
            update_job_idempotency_key(worker, &manifest)
        );
        assert!(idempotency_key_issue("ok-key").is_none());
        assert!(idempotency_key_issue("").is_some());
        assert!(idempotency_key_issue("line\nbreak").is_some());
    }
}
