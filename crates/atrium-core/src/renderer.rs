//! Pure renderer protocol/manifest/sandbox policy validation rules (P4-02).
//!
//! This module is deliberately free of I/O, async runtimes, databases and web frameworks. It
//! contains the deterministic rules shared by the contracts crate, the renderer orchestrator,
//! the worker `design.render` bridge and the adapter packages:
//!
//! - safe relative POSIX artifact paths (rejecting absolute paths, `..`, backslashes, drive/ADS
//!   colons, NUL/control characters and Windows device names);
//! - renderer limit validation with server-side hard caps, an adequate virtual address-space
//!   floor for .NET/GC workloads and **no low per-UID `RLIMIT_NPROC`** regression;
//! - `sha256:<64 lower hex>` hashing and artifact byte hash/size verification;
//! - the CONTRACTS §7.2 error-code classification table and strict classification validation;
//! - protocol version compatibility and adapter registration/selection with deterministic
//!   semver matching;
//! - normalized manifest rules (identity, request-order variants, safe/unique paths, declared
//!   variant paths, artifact caps, MIME/kind consistency, hash format);
//! - sandbox policy invariants (bubblewrap/Docker are security boundaries; process mode is
//!   explicitly dev-only and never a security boundary; read-only source, writable fresh output,
//!   no host HOME/SSH/Docker/DB/token exposure, disabled host network);
//! - source snapshot exclusion predicates (`.git`, `.env*`, keys and credentials).

use std::fmt;

use sha2::{Digest as _, Sha256};

/// Renderer adapter protocol major version.
pub const RENDERER_PROTOCOL_VERSION: u32 = 1;
/// Normalized manifest schema version.
pub const MANIFEST_VERSION: u32 = 1;
/// Maximum accepted artifact/path string length in bytes.
pub const MAX_PATH_BYTES: usize = 1024;
/// Minimum virtual address space granted to a renderer process (1 GiB). The contract default is
/// 6 GiB; `dotnet`/GC workloads need a generous address-space limit (renderer lesson).
pub const MIN_ADDRESS_SPACE_BYTES: u64 = 1024 * 1024 * 1024;
/// Minimum process limit accepted when a sandbox plan sets a per-UID `RLIMIT_NPROC`. Low values
/// break threads and user-namespace bubblewrap setups (renderer lesson).
pub const MIN_RLIMIT_NPROC: u64 = 4096;
/// Prefix/length constants for content hashes.
pub const SHA256_PREFIX: &str = "sha256:";
/// Expected length of `sha256:<64 lowercase hex>`.
pub const SHA256_WIRE_LEN: usize = 7 + 64;
/// Maximum number of variants accepted per render request.
pub const MAX_VARIANTS_PER_REQUEST: usize = 32;

/// Path validation failure for a relative POSIX output path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathRuleError {
    /// The path is empty.
    Empty,
    /// The path exceeds [`MAX_PATH_BYTES`].
    TooLong,
    /// The path is absolute (leading `/`).
    Absolute,
    /// The path contains a backslash.
    Backslash,
    /// The path contains a NUL byte.
    Nul,
    /// The path contains a non-printable control character.
    Control,
    /// The path contains `:` (drive prefix or NTFS alternate data stream).
    Colon,
    /// The path ends with `/`.
    TrailingSlash,
    /// A path segment is empty (consecutive slashes).
    EmptySegment,
    /// A path segment is `.`.
    CurrentDirectory,
    /// A path segment is `..`.
    ParentTraversal,
    /// A segment is a Windows device name or ends with a dot/space (unsafe on Windows hosts).
    ReservedName,
}

impl PathRuleError {
    /// Stable machine code used in validation issues/details.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::TooLong => "too_long",
            Self::Absolute => "absolute_path",
            Self::Backslash => "backslash",
            Self::Nul => "nul",
            Self::Control => "control_character",
            Self::Colon => "colon",
            Self::TrailingSlash => "trailing_slash",
            Self::EmptySegment => "empty_segment",
            Self::CurrentDirectory => "current_directory",
            Self::ParentTraversal => "parent_traversal",
            Self::ReservedName => "reserved_name",
        }
    }
}

impl fmt::Display for PathRuleError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

/// Validates a relative POSIX path under a render output/source tree.
///
/// `allow_current` permits the single path `"."` (used for `project.source_dir`). Every other
/// component must be non-empty, must not be `.` or `..`, and must not contain backslashes,
/// colons (drive prefixes/ADS), NUL or control characters. Windows reserved device names and
/// components ending in `.` or space are rejected so a Linux worker cannot produce paths that a
/// Windows client cannot represent safely.
///
/// # Errors
///
/// Returns the first [`PathRuleError`] encountered.
pub fn validate_relative_posix_path(path: &str, allow_current: bool) -> Result<(), PathRuleError> {
    if path.is_empty() {
        return Err(PathRuleError::Empty);
    }
    if path.len() > MAX_PATH_BYTES {
        return Err(PathRuleError::TooLong);
    }
    if path.contains('\0') {
        return Err(PathRuleError::Nul);
    }
    if path.chars().any(char::is_control) {
        return Err(PathRuleError::Control);
    }
    if path.starts_with('/') {
        return Err(PathRuleError::Absolute);
    }
    if path.contains('\\') {
        return Err(PathRuleError::Backslash);
    }
    if path.contains(':') {
        return Err(PathRuleError::Colon);
    }
    if path.ends_with('/') {
        return Err(PathRuleError::TrailingSlash);
    }
    if allow_current && path == "." {
        return Ok(());
    }
    for segment in path.split('/') {
        if segment.is_empty() {
            return Err(PathRuleError::EmptySegment);
        }
        if segment == "." {
            return Err(PathRuleError::CurrentDirectory);
        }
        if segment == ".." {
            return Err(PathRuleError::ParentTraversal);
        }
        if segment.ends_with('.') || segment.ends_with(' ') || is_windows_reserved_name(segment) {
            return Err(PathRuleError::ReservedName);
        }
    }
    Ok(())
}

/// True when `segment` is a Windows reserved device name (`CON`, `PRN`, `AUX`, `NUL`, `COM1`-`9`,
/// `LPT1`-`9`), including names with an extension such as `CON.txt`.
#[must_use]
pub fn is_windows_reserved_name(segment: &str) -> bool {
    let stem = segment.split('.').next().unwrap_or(segment);
    let upper = stem.to_ascii_uppercase();
    matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || upper
            .strip_prefix("COM")
            .is_some_and(|rest| rest.len() == 1 && matches!(rest.as_bytes()[0], b'1'..=b'9'))
        || upper
            .strip_prefix("LPT")
            .is_some_and(|rest| rest.len() == 1 && matches!(rest.as_bytes()[0], b'1'..=b'9'))
}

/// True when `value` is a valid `sha256:<64 lowercase hex>` content hash.
#[must_use]
pub fn is_valid_sha256_wire(value: &str) -> bool {
    let Some(hex) = value.strip_prefix(SHA256_PREFIX) else {
        return false;
    };
    hex.len() == 64
        && hex
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// Computes the lowercase hex SHA-256 digest of `bytes`.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(64);
    for byte in digest {
        let _ = fmt::Write::write_fmt(&mut output, format_args!("{byte:02x}"));
    }
    output
}

/// Computes the canonical `sha256:<64 lowercase hex>` wire hash of `bytes`.
#[must_use]
pub fn sha256_wire(bytes: &[u8]) -> String {
    format!("{SHA256_PREFIX}{}", sha256_hex(bytes))
}

/// Computed digest and size of an artifact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactDigest {
    /// Canonical `sha256:<64 lowercase hex>` hash.
    pub sha256: String,
    /// Byte length.
    pub size_bytes: u64,
}

/// Computes the digest and size of artifact bytes.
#[must_use]
pub fn compute_artifact_digest(bytes: &[u8]) -> ArtifactDigest {
    ArtifactDigest {
        sha256: sha256_wire(bytes),
        size_bytes: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
    }
}

/// Expected hash/size pair for artifact verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArtifactDigestExpectation<'a> {
    /// Declared `sha256:...` hash.
    pub sha256: &'a str,
    /// Declared byte size.
    pub size_bytes: u64,
}

/// Artifact hash/size verification failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArtifactDigestError {
    /// The expected hash is not `sha256:<64 lowercase hex>`.
    InvalidHashFormat,
    /// Actual byte size differs from the declared size.
    SizeMismatch {
        /// Declared size.
        expected: u64,
        /// Actual size.
        actual: u64,
    },
    /// Actual SHA-256 differs from the declared hash.
    HashMismatch {
        /// Declared hash.
        expected: String,
        /// Actual hash.
        actual: String,
    },
}

impl ArtifactDigestError {
    /// Stable machine code (`hash_mismatch` / `artifact_io_failed`).
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::InvalidHashFormat | Self::HashMismatch { .. } | Self::SizeMismatch { .. } => {
                "hash_mismatch"
            }
        }
    }
}

impl fmt::Display for ArtifactDigestError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidHashFormat => {
                formatter.write_str("declared artifact hash is not sha256:<64 lowercase hex>")
            }
            Self::SizeMismatch { expected, actual } => {
                write!(
                    formatter,
                    "artifact size mismatch: declared {expected} bytes, actual {actual} bytes"
                )
            }
            Self::HashMismatch { expected, actual } => {
                write!(
                    formatter,
                    "artifact hash mismatch: declared {expected}, actual {actual}"
                )
            }
        }
    }
}

/// Verifies artifact bytes against a declared hash and size.
///
/// # Errors
///
/// Returns [`ArtifactDigestError`] on invalid hash format, size mismatch or hash mismatch.
pub fn verify_artifact_bytes(
    bytes: &[u8],
    expected: &ArtifactDigestExpectation<'_>,
) -> Result<(), ArtifactDigestError> {
    if !is_valid_sha256_wire(expected.sha256) {
        return Err(ArtifactDigestError::InvalidHashFormat);
    }
    let actual_size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if actual_size != expected.size_bytes {
        return Err(ArtifactDigestError::SizeMismatch {
            expected: expected.size_bytes,
            actual: actual_size,
        });
    }
    let actual = sha256_wire(bytes);
    if actual != expected.sha256 {
        return Err(ArtifactDigestError::HashMismatch {
            expected: expected.sha256.to_owned(),
            actual,
        });
    }
    Ok(())
}

/// Tracks bytes consumed against a bounded output cap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputBudget {
    limit_bytes: u64,
    used_bytes: u64,
}

impl OutputBudget {
    /// Creates a fresh budget with the given byte cap.
    #[must_use]
    pub const fn new(limit_bytes: u64) -> Self {
        Self {
            limit_bytes,
            used_bytes: 0,
        }
    }

    /// Attempts to account `bytes` more output; returns `false` when the cap would be exceeded.
    pub fn consume(&mut self, bytes: u64) -> bool {
        match self.used_bytes.checked_add(bytes) {
            Some(total) if total <= self.limit_bytes => {
                self.used_bytes = total;
                true
            }
            _ => false,
        }
    }

    /// Bytes consumed so far.
    #[must_use]
    pub const fn used(&self) -> u64 {
        self.used_bytes
    }

    /// Configured cap.
    #[must_use]
    pub const fn limit(&self) -> u64 {
        self.limit_bytes
    }
}

/// Renderer resource/artifact limits (mirrors the protocol `limits` object).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RendererLimits {
    /// Wall-clock timeout in milliseconds.
    pub wall_timeout_ms: u64,
    /// CPU time limit in seconds.
    pub cpu_seconds: u64,
    /// Memory limit in bytes.
    pub memory_bytes: u64,
    /// Virtual address-space limit in bytes (must be adequate for .NET/GC).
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

impl Default for RendererLimits {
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

/// Server-side hard caps bounding adapter-requested limits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RendererLimitCaps {
    /// Maximum accepted wall timeout.
    pub max_wall_timeout_ms: u64,
    /// Maximum accepted CPU seconds.
    pub max_cpu_seconds: u64,
    /// Maximum accepted memory bytes.
    pub max_memory_bytes: u64,
    /// Maximum accepted address-space bytes.
    pub max_address_space_bytes: u64,
    /// Maximum accepted artifact count.
    pub max_artifacts: u64,
    /// Maximum accepted single-artifact bytes.
    pub max_artifact_bytes: u64,
    /// Maximum accepted total artifact bytes.
    pub max_total_artifact_bytes: u64,
    /// Maximum accepted adapter output bytes.
    pub max_output_bytes: u64,
}

impl Default for RendererLimitCaps {
    fn default() -> Self {
        Self {
            max_wall_timeout_ms: 1_800_000,
            max_cpu_seconds: 1_800,
            max_memory_bytes: 8_589_934_592,
            max_address_space_bytes: 17_179_869_184,
            max_artifacts: 1_000,
            max_artifact_bytes: 268_435_456,
            max_total_artifact_bytes: 1_073_741_824,
            max_output_bytes: 16_777_216,
        }
    }
}

/// One renderer limit rule violation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LimitViolation {
    /// A numeric limit is zero.
    Zero(&'static str),
    /// A numeric limit exceeds the configured server cap.
    AboveCap {
        /// Field path.
        path: &'static str,
        /// Requested value.
        requested: u64,
        /// Server cap.
        cap: u64,
    },
    /// Single-artifact limit exceeds total-artifact limit.
    ArtifactExceedsTotal,
    /// Virtual address space is below the adequate-for-GC floor.
    AddressSpaceTooLow {
        /// Requested address space.
        address_space_bytes: u64,
        /// Minimum acceptable floor.
        minimum: u64,
    },
    /// Virtual address space is smaller than the memory limit.
    AddressSpaceBelowMemory {
        /// Requested address space.
        address_space_bytes: u64,
        /// Requested memory limit.
        memory_bytes: u64,
    },
}

impl LimitViolation {
    /// JSON-pointer-like field path for the violation.
    #[must_use]
    pub const fn path(&self) -> &'static str {
        match self {
            Self::Zero(path) | Self::AboveCap { path, .. } => path,
            Self::ArtifactExceedsTotal => "/max_artifact_bytes",
            Self::AddressSpaceTooLow { .. } | Self::AddressSpaceBelowMemory { .. } => {
                "/address_space_bytes"
            }
        }
    }

    /// Stable short message (never contains host paths or secrets).
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::Zero(_) => "Must be greater than 0.".to_owned(),
            Self::AboveCap { requested, cap, .. } => {
                format!("Exceeds the server cap of {cap} (requested {requested}).")
            }
            Self::ArtifactExceedsTotal => "Must not exceed max_total_artifact_bytes.".to_owned(),
            Self::AddressSpaceTooLow { minimum, .. } => {
                format!("Must be at least {minimum} bytes for toolchain GC/threads.")
            }
            Self::AddressSpaceBelowMemory { .. } => "Must be at least memory_bytes.".to_owned(),
        }
    }
}

/// Validates renderer limits against the server hard caps and renderer lessons.
///
/// # Errors
///
/// Returns every [`LimitViolation`] found.
pub fn validate_render_limits(
    limits: &RendererLimits,
    caps: &RendererLimitCaps,
) -> Result<(), Vec<LimitViolation>> {
    let mut violations = Vec::new();
    let checks: [(&'static str, u64, u64); 8] = [
        (
            "/wall_timeout_ms",
            limits.wall_timeout_ms,
            caps.max_wall_timeout_ms,
        ),
        ("/cpu_seconds", limits.cpu_seconds, caps.max_cpu_seconds),
        ("/memory_bytes", limits.memory_bytes, caps.max_memory_bytes),
        (
            "/address_space_bytes",
            limits.address_space_bytes,
            caps.max_address_space_bytes,
        ),
        ("/max_artifacts", limits.max_artifacts, caps.max_artifacts),
        (
            "/max_artifact_bytes",
            limits.max_artifact_bytes,
            caps.max_artifact_bytes,
        ),
        (
            "/max_total_artifact_bytes",
            limits.max_total_artifact_bytes,
            caps.max_total_artifact_bytes,
        ),
        (
            "/max_output_bytes",
            limits.max_output_bytes,
            caps.max_output_bytes,
        ),
    ];
    for (path, value, cap) in checks {
        if value == 0 {
            violations.push(LimitViolation::Zero(path));
        } else if value > cap {
            violations.push(LimitViolation::AboveCap {
                path,
                requested: value,
                cap,
            });
        }
    }
    if limits.max_artifact_bytes > limits.max_total_artifact_bytes {
        violations.push(LimitViolation::ArtifactExceedsTotal);
    }
    if limits.address_space_bytes < MIN_ADDRESS_SPACE_BYTES {
        violations.push(LimitViolation::AddressSpaceTooLow {
            address_space_bytes: limits.address_space_bytes,
            minimum: MIN_ADDRESS_SPACE_BYTES,
        });
    } else if limits.address_space_bytes < limits.memory_bytes {
        violations.push(LimitViolation::AddressSpaceBelowMemory {
            address_space_bytes: limits.address_space_bytes,
            memory_bytes: limits.memory_bytes,
        });
    }
    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations)
    }
}

/// Renderer failure classification exposed on the adapter protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RendererFailureClass {
    /// Infrastructure-shaped failure: never consumes a task attempt.
    Infrastructure,
    /// Task-attributable failure: flows through normal retry/review policy.
    Task,
}

impl RendererFailureClass {
    /// Stable wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Infrastructure => "infrastructure",
            Self::Task => "task",
        }
    }
}

/// Renderer error-code table from CONTRACTS §7.2 with classification mapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RendererErrorKind {
    /// Toolchain (dotnet/node/etc.) not resolved in sandbox.
    ToolchainMissing,
    /// Toolchain version does not match project profile.
    ToolchainMismatch,
    /// Sandbox unavailable.
    SandboxUnavailable,
    /// Sandbox failed to start.
    SandboxStartFailed,
    /// Sandbox resource limit exceeded.
    SandboxLimitExceeded,
    /// Wall/CPU timeout.
    Timeout,
    /// Out of memory.
    Oom,
    /// Output byte cap exceeded.
    OutputLimit,
    /// Adapter process crashed.
    RendererCrash,
    /// Malformed NDJSON/protocol violation.
    ProtocolError,
    /// Manifest failed validation.
    ManifestInvalid,
    /// Artifact IO failure.
    ArtifactIoFailed,
    /// Artifact hash mismatch.
    HashMismatch,
    /// Project build failed.
    BuildFailed,
    /// Project adapter profile config invalid.
    ConfigInvalid,
    /// Validate action found source/config violations.
    ValidationFailed,
    /// Renderer binary/adapters out of sync with expected build.
    RendererStaleBuild,
}

impl RendererErrorKind {
    /// Every known renderer error code in deterministic order.
    pub const ALL: &'static [Self] = &[
        Self::ToolchainMissing,
        Self::ToolchainMismatch,
        Self::SandboxUnavailable,
        Self::SandboxStartFailed,
        Self::SandboxLimitExceeded,
        Self::Timeout,
        Self::Oom,
        Self::OutputLimit,
        Self::RendererCrash,
        Self::ProtocolError,
        Self::ManifestInvalid,
        Self::ArtifactIoFailed,
        Self::HashMismatch,
        Self::BuildFailed,
        Self::ConfigInvalid,
        Self::ValidationFailed,
        Self::RendererStaleBuild,
    ];

    /// Parses a stable `snake_case` error code.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|kind| kind.as_str() == raw)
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

    /// Returns the classification required by CONTRACTS §7.2.
    #[must_use]
    pub const fn classification(self) -> RendererFailureClass {
        match self {
            Self::BuildFailed | Self::ConfigInvalid | Self::ValidationFailed => {
                RendererFailureClass::Task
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
            | Self::RendererStaleBuild => RendererFailureClass::Infrastructure,
        }
    }

    /// True when the code is an infrastructure failure.
    #[must_use]
    pub const fn is_infrastructure(self) -> bool {
        matches!(self.classification(), RendererFailureClass::Infrastructure)
    }
}

/// Validates an adapter-proposed classification against the contract table.
///
/// # Errors
///
/// Returns `protocol_error` when the classification does not match the code.
pub fn validate_error_classification(
    code: RendererErrorKind,
    proposed: RendererFailureClass,
) -> Result<(), RendererRuleError> {
    if code.classification() != proposed {
        return Err(RendererRuleError::ClassificationMismatch {
            code: code.as_str(),
        });
    }
    Ok(())
}

/// Pure protocol/rule error with a stable renderer error code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RendererRuleError {
    /// Requested protocol version is not supported.
    UnsupportedProtocol {
        /// Requested major version.
        requested: u32,
        /// Supported major versions.
        supported: Vec<u32>,
    },
    /// Malformed NDJSON or protocol shape.
    MalformedMessage,
    /// Proposed error classification does not match the code table.
    ClassificationMismatch {
        /// Renderer error code.
        code: &'static str,
    },
    /// Manifest rule violations.
    ManifestInvalid {
        /// Deterministically ordered violations.
        violations: Vec<ManifestViolation>,
    },
}

impl RendererRuleError {
    /// Stable wire error code (`protocol_unsupported`, `protocol_error`, `manifest_invalid`).
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::UnsupportedProtocol { .. } => "protocol_unsupported",
            Self::MalformedMessage | Self::ClassificationMismatch { .. } => "protocol_error",
            Self::ManifestInvalid { .. } => "manifest_invalid",
        }
    }

    /// True when this is an infrastructure-shaped failure (all rule errors are infrastructure).
    #[must_use]
    pub const fn is_infrastructure(&self) -> bool {
        true
    }
}

impl fmt::Display for RendererRuleError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedProtocol { requested, .. } => {
                write!(
                    formatter,
                    "renderer protocol version {requested} is not supported"
                )
            }
            Self::MalformedMessage => formatter.write_str("malformed renderer protocol message"),
            Self::ClassificationMismatch { code } => {
                write!(
                    formatter,
                    "classification mismatch for renderer error code {code}"
                )
            }
            Self::ManifestInvalid { violations } => {
                write!(
                    formatter,
                    "render manifest failed validation ({} issues)",
                    violations.len()
                )
            }
        }
    }
}

/// Validates that an exact protocol major version is supported by the adapter.
///
/// # Errors
///
/// Returns [`RendererRuleError::UnsupportedProtocol`] when the major version is not 1 or the
/// adapter does not advertise it.
pub fn validate_protocol_compatibility(
    requested: u32,
    adapter_supported: &[u32],
) -> Result<(), RendererRuleError> {
    if requested == RENDERER_PROTOCOL_VERSION && adapter_supported.contains(&requested) {
        Ok(())
    } else {
        Err(RendererRuleError::UnsupportedProtocol {
            requested,
            supported: adapter_supported.to_vec(),
        })
    }
}

/// NDJSON message type tag classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdapterMessageType {
    /// `log` message.
    Log,
    /// `progress` message.
    Progress,
    /// Terminal `result` message.
    Result,
    /// Terminal `error` message.
    Error,
    /// Unknown future message type ignored within protocol v1.
    Unknown,
}

impl AdapterMessageType {
    /// Parses a `type` tag; unknown tags map to [`Self::Unknown`].
    #[must_use]
    pub fn from_tag(tag: &str) -> Self {
        match tag {
            "log" => Self::Log,
            "progress" => Self::Progress,
            "result" => Self::Result,
            "error" => Self::Error,
            _ => Self::Unknown,
        }
    }

    /// True for terminal message types.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Result | Self::Error)
    }
}

/// One manifest validation issue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestViolation {
    /// JSON pointer-ish field path.
    pub path: String,
    /// Stable issue code.
    pub code: &'static str,
    /// Short human-readable message.
    pub message: String,
}

impl ManifestViolation {
    /// Creates a violation.
    #[must_use]
    pub fn new(path: impl Into<String>, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            code,
            message: message.into(),
        }
    }
}

/// Viewport rule helper (width/height/scale).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewportRule {
    /// Width in CSS pixels.
    pub width: u32,
    /// Height in CSS pixels.
    pub height: u32,
    /// Device scale factor.
    pub device_scale_factor: f64,
}

/// Request variant rule helper for manifest validation.
#[derive(Debug, Clone, PartialEq)]
pub struct RequestVariantRule {
    /// Variant id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Viewport.
    pub viewport: ViewportRule,
    /// Route.
    pub route: Option<String>,
}

/// Manifest artifact rule helper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestArtifactRule {
    /// Relative POSIX path under the output directory.
    pub path: String,
    /// Artifact kind wire name.
    pub kind: String,
    /// Lowercase MIME type.
    pub mime: String,
    /// `sha256:<64 lower hex>` hash.
    pub sha256: String,
    /// Byte size.
    pub size_bytes: u64,
    /// Optional owning variant id.
    pub variant_id: Option<String>,
}

/// Manifest variant rule helper.
#[derive(Debug, Clone, PartialEq)]
pub struct ManifestVariantRule {
    /// Variant id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Viewport.
    pub viewport: ViewportRule,
    /// Route.
    pub route: Option<String>,
    /// Relative preview HTML path.
    pub preview_path: String,
    /// Optional relative screenshot path.
    pub screenshot_path: Option<String>,
    /// Relative paths belonging to the variant.
    pub artifact_paths: Vec<String>,
}

/// Normalized manifest rule projection.
#[derive(Debug, Clone, PartialEq)]
pub struct ManifestRules {
    /// `manifest_version` field.
    pub manifest_version: u32,
    /// `request_id` field.
    pub request_id: String,
    /// Adapter name.
    pub adapter_name: String,
    /// Adapter semver.
    pub adapter_version: String,
    /// Adapter protocol version.
    pub adapter_protocol_version: u32,
    /// Source commit field.
    pub source_commit: String,
    /// Manifest variants.
    pub variants: Vec<ManifestVariantRule>,
    /// Manifest artifacts.
    pub artifacts: Vec<ManifestArtifactRule>,
}

/// Request context for manifest validation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ManifestRequestRules<'a> {
    /// Expected request id.
    pub request_id: &'a str,
    /// Expected adapter name.
    pub adapter_name: &'a str,
    /// Expected source commit.
    pub source_commit: &'a str,
    /// True when validating a `validate` action result (no files required).
    pub validate_action: bool,
    /// Requested variants in order.
    pub variants: &'a [RequestVariantRule],
    /// Resource limits.
    pub limits: &'a RendererLimits,
}

/// Validates normalized manifest rules purely (no file I/O).
///
/// # Errors
///
/// Returns deterministically sorted [`ManifestViolation`] entries wrapped in
/// [`RendererRuleError::ManifestInvalid`].
pub fn validate_manifest_rules(
    manifest: &ManifestRules,
    request: &ManifestRequestRules<'_>,
) -> Result<(), RendererRuleError> {
    let mut issues = Vec::new();
    if manifest.manifest_version != MANIFEST_VERSION {
        issues.push(ManifestViolation::new(
            "/manifest_version",
            "invalid_enum",
            "Unsupported manifest version.",
        ));
    }
    if manifest.request_id != request.request_id {
        issues.push(ManifestViolation::new(
            "/request_id",
            "conflict",
            "Manifest request id does not match the render request.",
        ));
    }
    if manifest.adapter_name != request.adapter_name {
        issues.push(ManifestViolation::new(
            "/adapter/name",
            "conflict",
            "Manifest adapter does not match the render request.",
        ));
    }
    if manifest.adapter_protocol_version != RENDERER_PROTOCOL_VERSION {
        issues.push(ManifestViolation::new(
            "/adapter/protocol_version",
            "invalid_enum",
            "Adapter protocol version must be 1.",
        ));
    }
    if is_semver(&manifest.adapter_version).is_none() {
        issues.push(ManifestViolation::new(
            "/adapter/version",
            "invalid_format",
            "Adapter version must be a semver string.",
        ));
    }
    if manifest.source_commit != request.source_commit {
        issues.push(ManifestViolation::new(
            "/source_commit",
            "conflict",
            "Manifest source commit does not match the render request.",
        ));
    }
    validate_manifest_variants(manifest, request, &mut issues);
    validate_manifest_artifacts(manifest, request, &mut issues);
    if issues.is_empty() {
        Ok(())
    } else {
        issues.sort_by(|left, right| {
            left.path
                .cmp(&right.path)
                .then_with(|| left.code.cmp(right.code))
                .then_with(|| left.message.cmp(&right.message))
        });
        Err(RendererRuleError::ManifestInvalid { violations: issues })
    }
}

fn validate_manifest_variants(
    manifest: &ManifestRules,
    request: &ManifestRequestRules<'_>,
    issues: &mut Vec<ManifestViolation>,
) {
    if manifest.variants.len() != request.variants.len() {
        issues.push(ManifestViolation::new(
            "/variants",
            "invalid_value",
            "Manifest must contain one variant per requested variant.",
        ));
    }
    for (index, variant) in manifest.variants.iter().enumerate() {
        let prefix = format!("/variants/{index}");
        if let Some(expected) = request.variants.get(index) {
            if expected.id != variant.id {
                issues.push(ManifestViolation::new(
                    format!("{prefix}/id"),
                    "invalid_value",
                    "Variants must match the request order.",
                ));
            }
            if expected.name != variant.name {
                issues.push(ManifestViolation::new(
                    format!("{prefix}/name"),
                    "invalid_value",
                    "Variant name does not match the request.",
                ));
            }
            if expected.route != variant.route {
                issues.push(ManifestViolation::new(
                    format!("{prefix}/route"),
                    "invalid_value",
                    "Variant route does not match the request.",
                ));
            }
            if !viewport_matches(&expected.viewport, &variant.viewport) {
                issues.push(ManifestViolation::new(
                    format!("{prefix}/viewport"),
                    "invalid_value",
                    "Variant viewport does not match the request.",
                ));
            }
        }
        if let Err(error) = validate_relative_posix_path(&variant.preview_path, false) {
            issues.push(ManifestViolation::new(
                format!("{prefix}/preview_path"),
                "invalid_path",
                format!("Must be a relative POSIX path under the output directory ({error})."),
            ));
        }
        if let Some(screenshot) = variant.screenshot_path.as_deref()
            && let Err(error) = validate_relative_posix_path(screenshot, false)
        {
            issues.push(ManifestViolation::new(
                format!("{prefix}/screenshot_path"),
                "invalid_path",
                format!("Must be a relative POSIX path under the output directory ({error})."),
            ));
        }
        let mut seen_paths = std::collections::BTreeSet::new();
        for (path_index, path) in variant.artifact_paths.iter().enumerate() {
            if let Err(error) = validate_relative_posix_path(path, false) {
                issues.push(ManifestViolation::new(
                    format!("{prefix}/artifact_paths/{path_index}"),
                    "invalid_path",
                    format!("Must be a relative POSIX path under the output directory ({error})."),
                ));
            }
            if !seen_paths.insert(path.as_str()) {
                issues.push(ManifestViolation::new(
                    format!("{prefix}/artifact_paths/{path_index}"),
                    "duplicate",
                    "Variant artifact paths must be unique.",
                ));
            }
        }
    }
}

#[allow(clippy::too_many_lines)]
fn validate_manifest_artifacts(
    manifest: &ManifestRules,
    request: &ManifestRequestRules<'_>,
    issues: &mut Vec<ManifestViolation>,
) {
    let count = u64::try_from(manifest.artifacts.len()).unwrap_or(u64::MAX);
    if count > request.limits.max_artifacts {
        issues.push(ManifestViolation::new(
            "/artifacts",
            "too_many",
            "Artifact count exceeds max_artifacts.",
        ));
    }
    let mut declared: std::collections::BTreeMap<&str, &ManifestArtifactRule> =
        std::collections::BTreeMap::new();
    let mut total_bytes: u64 = 0;
    let variant_ids: std::collections::BTreeSet<&str> = manifest
        .variants
        .iter()
        .map(|variant| variant.id.as_str())
        .collect();
    for (index, artifact) in manifest.artifacts.iter().enumerate() {
        let prefix = format!("/artifacts/{index}");
        if let Err(error) = validate_relative_posix_path(&artifact.path, false) {
            issues.push(ManifestViolation::new(
                format!("{prefix}/path"),
                "invalid_path",
                format!("Must be a relative POSIX path under the output directory ({error})."),
            ));
        }
        if declared.insert(artifact.path.as_str(), artifact).is_some() {
            issues.push(ManifestViolation::new(
                format!("{prefix}/path"),
                "duplicate",
                "Artifact paths must be unique.",
            ));
        }
        if artifact.size_bytes > request.limits.max_artifact_bytes {
            issues.push(ManifestViolation::new(
                format!("{prefix}/size_bytes"),
                "out_of_range",
                "Artifact exceeds max_artifact_bytes.",
            ));
        }
        total_bytes = total_bytes.saturating_add(artifact.size_bytes);
        if let Some(variant_id) = artifact.variant_id.as_deref()
            && !variant_ids.contains(variant_id)
        {
            issues.push(ManifestViolation::new(
                format!("{prefix}/variant_id"),
                "invalid_value",
                "Artifact variant_id does not match a manifest variant.",
            ));
        }
        if !is_valid_sha256_wire(&artifact.sha256) {
            issues.push(ManifestViolation::new(
                format!("{prefix}/sha256"),
                "invalid_format",
                "Must be sha256:<64 lowercase hex>.",
            ));
        }
        if !is_valid_mime(&artifact.mime) {
            issues.push(ManifestViolation::new(
                format!("{prefix}/mime"),
                "invalid_format",
                "Must be a lowercase IANA MIME type.",
            ));
        }
        if !is_known_kind(&artifact.kind) {
            issues.push(ManifestViolation::new(
                format!("{prefix}/kind"),
                "invalid_enum",
                "Unknown renderer artifact kind.",
            ));
        } else if is_valid_mime(&artifact.mime)
            && !kind_mime_compatible(&artifact.kind, &artifact.mime)
        {
            issues.push(ManifestViolation::new(
                format!("{prefix}/mime"),
                "invalid_value",
                "MIME type is not compatible with the artifact kind.",
            ));
        }
    }
    if total_bytes > request.limits.max_total_artifact_bytes {
        issues.push(ManifestViolation::new(
            "/artifacts",
            "out_of_range",
            "Total artifact bytes exceed max_total_artifact_bytes.",
        ));
    }
    for (index, variant) in manifest.variants.iter().enumerate() {
        let prefix = format!("/variants/{index}");
        let in_variant = |path: &str| variant.artifact_paths.iter().any(|entry| entry == path);
        if !request.validate_action {
            if !in_variant(&variant.preview_path) {
                issues.push(ManifestViolation::new(
                    format!("{prefix}/preview_path"),
                    "invalid_value",
                    "Preview path must be declared in artifact_paths.",
                ));
            }
            match declared.get(variant.preview_path.as_str()) {
                Some(artifact) if artifact.kind == "preview_html" => {}
                Some(_) => issues.push(ManifestViolation::new(
                    format!("{prefix}/preview_path"),
                    "invalid_value",
                    "Preview path must reference a preview_html artifact.",
                )),
                None => issues.push(ManifestViolation::new(
                    format!("{prefix}/preview_path"),
                    "invalid_value",
                    "Preview path is not declared in manifest artifacts.",
                )),
            }
            if let Some(screenshot) = variant.screenshot_path.as_deref() {
                if !in_variant(screenshot) {
                    issues.push(ManifestViolation::new(
                        format!("{prefix}/screenshot_path"),
                        "invalid_value",
                        "Screenshot path must be declared in artifact_paths.",
                    ));
                }
                match declared.get(screenshot) {
                    Some(artifact) if artifact.kind == "screenshot" => {}
                    Some(_) => issues.push(ManifestViolation::new(
                        format!("{prefix}/screenshot_path"),
                        "invalid_value",
                        "Screenshot path must reference a screenshot artifact.",
                    )),
                    None => issues.push(ManifestViolation::new(
                        format!("{prefix}/screenshot_path"),
                        "invalid_value",
                        "Screenshot path is not declared in manifest artifacts.",
                    )),
                }
            }
            for (path_index, path) in variant.artifact_paths.iter().enumerate() {
                if !declared.contains_key(path.as_str()) {
                    issues.push(ManifestViolation::new(
                        format!("{prefix}/artifact_paths/{path_index}"),
                        "invalid_value",
                        "Variant path is not declared in manifest artifacts.",
                    ));
                }
            }
        }
    }
}

fn viewport_matches(expected: &ViewportRule, actual: &ViewportRule) -> bool {
    expected.width == actual.width
        && expected.height == actual.height
        && (expected.device_scale_factor - actual.device_scale_factor).abs() <= 1e-9
}

/// True when `mime` is a lowercase IANA-style `type/subtype` token accepted by the protocol.
#[must_use]
pub fn is_valid_mime(mime: &str) -> bool {
    if mime.is_empty() || mime.len() > 128 {
        return false;
    }
    let Some((kind, subtype)) = mime.split_once('/') else {
        return false;
    };
    if kind.is_empty() || subtype.is_empty() || subtype.contains('/') {
        return false;
    }
    mime.bytes().all(|byte| {
        byte.is_ascii_lowercase()
            || byte.is_ascii_digit()
            || matches!(byte, b'/' | b'+' | b'.' | b'-')
    })
}

/// True for the closed manifest artifact kind set.
#[must_use]
pub fn is_known_kind(kind: &str) -> bool {
    matches!(
        kind,
        "screenshot" | "preview_html" | "pdf" | "css" | "asset" | "log" | "metadata"
    )
}

/// Checks MIME compatibility for protocol artifact kinds.
#[must_use]
pub fn kind_mime_compatible(kind: &str, mime: &str) -> bool {
    match kind {
        "preview_html" => mime == "text/html",
        "css" => mime == "text/css",
        "pdf" => mime == "application/pdf",
        "screenshot" => matches!(mime, "image/png" | "image/jpeg" | "image/webp"),
        "metadata" => mime == "application/json",
        "log" => mime == "text/plain",
        "asset" => mime != "text/html" && mime != "text/css",
        _ => false,
    }
}

/// Renderer sandbox mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SandboxModeRule {
    /// Linux/WSL bubblewrap namespaces + mounts.
    Bubblewrap,
    /// Docker container sandbox.
    Docker,
    /// Dev/Windows fallback process containment (not a security boundary).
    Process,
}

impl SandboxModeRule {
    /// Stable mode name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Bubblewrap => "bubblewrap",
            Self::Docker => "docker",
            Self::Process => "process",
        }
    }
}

/// Pure sandbox policy projection checked by `validate_sandbox_policy`.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxPolicyCheck {
    /// Requested mode.
    pub mode: SandboxModeRule,
    /// Whether the plan claims to be a security boundary.
    pub security_boundary: bool,
    /// Whether the plan is explicitly labelled dev-only.
    pub dev_only: bool,
    /// True when host/external networking is disabled.
    pub network_disabled: bool,
    /// True when loopback is isolated inside the sandbox namespace (not host loopback).
    pub loopback_isolated: bool,
    /// True when the source snapshot mount is read-only.
    pub source_read_only: bool,
    /// True when the output mount is a fresh writable directory only.
    pub output_writable: bool,
    /// True when a host HOME/USERPROFILE path is mounted/passed through.
    pub host_home_exposed: bool,
    /// True when a Docker socket is mounted/visible.
    pub docker_socket_exposed: bool,
    /// True when the SSH agent is visible.
    pub ssh_agent_exposed: bool,
    /// Environment variable keys passed to the adapter.
    pub env_keys: Vec<String>,
    /// Optional per-UID `RLIMIT_NPROC` value.
    pub nproc_limit: Option<u64>,
    /// Limits requested.
    pub limits: RendererLimits,
}

/// Sandbox policy violation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SandboxViolation {
    /// Process mode must be marked dev-only.
    ProcessModeNotDevOnly,
    /// Process mode must not claim to be a security boundary.
    ProcessModeClaimsSecurityBoundary,
    /// Bubblewrap/Docker must be a real security boundary.
    SandboxModeNotSecurityBoundary,
    /// Host/external network must be disabled.
    NetworkEnabled,
    /// Loopback must be isolated inside the sandbox.
    LoopbackNotIsolated,
    /// Source snapshot must be read-only.
    SourceNotReadOnly,
    /// Output must be a writable fresh directory.
    OutputNotWritable,
    /// Host HOME was exposed.
    HostHomeExposed,
    /// Docker socket was exposed.
    DockerSocketExposed,
    /// SSH agent was exposed.
    SshAgentExposed,
    /// Environment key exposes host secrets/credentials.
    DangerousEnvKey(String),
    /// A low per-UID `RLIMIT_NPROC` was configured.
    LowNprocLimit(u64),
    /// Limits are invalid.
    InvalidLimits(String),
}

impl SandboxViolation {
    /// Stable short message.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::ProcessModeNotDevOnly => "Process mode must be labelled dev-only.".to_owned(),
            Self::ProcessModeClaimsSecurityBoundary => {
                "Process mode is not a security boundary.".to_owned()
            }
            Self::SandboxModeNotSecurityBoundary => {
                "Bubblewrap/Docker plans must be security boundaries.".to_owned()
            }
            Self::NetworkEnabled => "Host/external network must be disabled.".to_owned(),
            Self::LoopbackNotIsolated => {
                "Loopback networking must be isolated inside the sandbox.".to_owned()
            }
            Self::SourceNotReadOnly => "Source snapshot must be read-only.".to_owned(),
            Self::OutputNotWritable => "Output directory must be writable.".to_owned(),
            Self::HostHomeExposed => "Host HOME must not be exposed.".to_owned(),
            Self::DockerSocketExposed => "Docker socket must not be mounted.".to_owned(),
            Self::SshAgentExposed => "SSH agent must not be exposed.".to_owned(),
            Self::DangerousEnvKey(key) => {
                format!("Environment variable `{key}` must not be exposed to adapters.")
            }
            Self::LowNprocLimit(limit) => {
                format!("RLIMIT_NPROC {limit} is too low for bubblewrap user namespaces/threads.")
            }
            Self::InvalidLimits(reason) => format!("Invalid sandbox limits: {reason}"),
        }
    }
}

const FORBIDDEN_ADAPTER_ENV_PREFIXES: &[&str] = &[
    "ATRIUM_",
    "DATABASE_",
    "AWS_",
    "AZURE_",
    "GCP_",
    "GOOGLE_",
    "OPENAI_",
    "ANTHROPIC_",
    "GITHUB_",
    "GH_",
    "GITLAB_",
    "NPM_",
    "NODE_AUTH_",
    "DOCKER_",
    "KUBE",
    "VAULT_",
    "SSH_",
    "GPG_",
    "JWT_",
    "OAUTH_",
];

/// Returns true when an environment variable name would expose host secrets, tool config or
/// networking credentials to an adapter.
#[must_use]
pub fn is_forbidden_adapter_env_key(key: &str) -> bool {
    let upper = key.to_ascii_uppercase();
    if matches!(
        upper.as_str(),
        "SSH_AUTH_SOCK"
            | "SSH_AGENT_PID"
            | "DOCKER_HOST"
            | "DOCKER_CONFIG"
            | "DATABASE_URL"
            | "PGPASSWORD"
            | "NPM_TOKEN"
            | "NETRC"
            | "LD_PRELOAD"
            | "LD_LIBRARY_PATH"
            | "BASH_ENV"
            | "ENV"
            | "GIT_ASKPASS"
            | "GIT_SSH_COMMAND"
    ) {
        return true;
    }
    FORBIDDEN_ADAPTER_ENV_PREFIXES
        .iter()
        .any(|prefix| upper.starts_with(prefix))
        || crate::redaction::is_sensitive_field_name(key)
}

/// Validates sandbox policy invariants (pure; no capability assumptions).
///
/// # Errors
///
/// Returns every [`SandboxViolation`] found.
pub fn validate_sandbox_policy(policy: &SandboxPolicyCheck) -> Result<(), Vec<SandboxViolation>> {
    let mut violations = Vec::new();
    match policy.mode {
        SandboxModeRule::Process => {
            if !policy.dev_only {
                violations.push(SandboxViolation::ProcessModeNotDevOnly);
            }
            if policy.security_boundary {
                violations.push(SandboxViolation::ProcessModeClaimsSecurityBoundary);
            }
        }
        SandboxModeRule::Bubblewrap | SandboxModeRule::Docker => {
            if !policy.security_boundary {
                violations.push(SandboxViolation::SandboxModeNotSecurityBoundary);
            }
        }
    }
    if !policy.network_disabled {
        violations.push(SandboxViolation::NetworkEnabled);
    }
    if !policy.loopback_isolated {
        violations.push(SandboxViolation::LoopbackNotIsolated);
    }
    if !policy.source_read_only {
        violations.push(SandboxViolation::SourceNotReadOnly);
    }
    if !policy.output_writable {
        violations.push(SandboxViolation::OutputNotWritable);
    }
    if policy.host_home_exposed {
        violations.push(SandboxViolation::HostHomeExposed);
    }
    if policy.docker_socket_exposed {
        violations.push(SandboxViolation::DockerSocketExposed);
    }
    if policy.ssh_agent_exposed {
        violations.push(SandboxViolation::SshAgentExposed);
    }
    for key in &policy.env_keys {
        if is_forbidden_adapter_env_key(key) {
            violations.push(SandboxViolation::DangerousEnvKey(key.clone()));
        }
    }
    if let Some(limit) = policy.nproc_limit
        && limit < MIN_RLIMIT_NPROC
    {
        violations.push(SandboxViolation::LowNprocLimit(limit));
    }
    if let Err(issues) = validate_render_limits(&policy.limits, &RendererLimitCaps::default()) {
        for issue in issues {
            violations.push(SandboxViolation::InvalidLimits(format!(
                "{}: {}",
                issue.path(),
                issue.message()
            )));
        }
    }
    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations)
    }
}

/// Required guard variable name forbidding host PATH edits by .NET global tools.
pub const DOTNET_ADD_GLOBAL_TOOLS_TO_PATH: &str = "DOTNET_ADD_GLOBAL_TOOLS_TO_PATH";

/// Verifies the required `.NET` global-tool guard is set to `false` and no host secret key is
/// present in an adapter environment map.
///
/// # Errors
///
/// Returns a short violation description when the guard is missing/wrong or a forbidden key is
/// present.
pub fn validate_adapter_env_guards<'a>(
    entries: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Result<(), String> {
    let mut guard_seen = false;
    for (key, value) in entries {
        if key == DOTNET_ADD_GLOBAL_TOOLS_TO_PATH && value.eq_ignore_ascii_case("false") {
            guard_seen = true;
        }
        if is_forbidden_adapter_env_key(key) {
            return Err(format!("forbidden adapter environment key `{key}`"));
        }
    }
    if guard_seen {
        Ok(())
    } else {
        Err(format!(
            "{DOTNET_ADD_GLOBAL_TOOLS_TO_PATH} must be set to false"
        ))
    }
}

/// True when a repository-relative POSIX path must be excluded from a renderer source snapshot
/// (`.git`, `.env*`, keys, credentials and secret stores).
#[must_use]
pub fn is_excluded_snapshot_path(relative_posix: &str) -> bool {
    let normalized = relative_posix.trim_start_matches("./").replace('\\', "/");
    if normalized.is_empty() {
        return false;
    }
    let segments: Vec<&str> = normalized.split('/').collect();
    for segment in &segments {
        let lower = segment.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            ".git"
                | ".ssh"
                | ".gnupg"
                | ".aws"
                | ".docker"
                | ".azure"
                | ".kube"
                | ".netrc"
                | ".npmrc"
                | ".git-credentials"
                | ".pypirc"
                | "id_rsa"
                | "id_dsa"
                | "id_ecdsa"
                | "id_ed25519"
                | "known_hosts"
                | "authorized_keys"
        ) {
            return true;
        }
        if lower.starts_with(".env") || lower == ".env" || lower.starts_with("id_rsa.") {
            return true;
        }
        if lower.starts_with("id_ed25519.") || lower.starts_with("id_ecdsa.") {
            return true;
        }
    }
    let Some(file_name) = segments.last() else {
        return false;
    };
    let lower = file_name.to_ascii_lowercase();
    if lower.starts_with(".env") {
        return true;
    }
    if let Some((_, extension)) = lower.rsplit_once('.')
        && matches!(
            extension,
            "pem" | "key" | "p12" | "pfx" | "jks" | "keystore" | "kdbx" | "crt" | "cer" | "der"
        )
    {
        return true;
    }
    matches!(
        lower.as_str(),
        "credentials"
            | "credentials.json"
            | "credentials.yaml"
            | "credentials.yml"
            | "secrets.yaml"
            | "secrets.yml"
            | "secrets.json"
            | "secrets.toml"
            | "service-account.json"
    )
}

/// Parsed semantic version `major.minor.patch`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SemVer {
    /// Major version.
    pub major: u64,
    /// Minor version.
    pub minor: u64,
    /// Patch version.
    pub patch: u64,
}

impl SemVer {
    /// Parses a strict `major.minor.patch` semver (numeric only, no pre-release/build suffix).
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let mut parts = raw.trim().split('.');
        let major = parse_semver_component(parts.next()?)?;
        let minor = parse_semver_component(parts.next()?)?;
        let patch = parse_semver_component(parts.next()?)?;
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            major,
            minor,
            patch,
        })
    }
}

fn parse_semver_component(raw: &str) -> Option<u64> {
    if raw.is_empty() || raw.len() > 9 || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    if raw.len() > 1 && raw.starts_with('0') {
        return None;
    }
    raw.parse().ok()
}

impl fmt::Display for SemVer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// True when `raw` parses as a strict semantic version.
#[must_use]
pub fn is_semver(raw: &str) -> Option<SemVer> {
    SemVer::parse(raw)
}

/// Adapter version selection constraint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionConstraint {
    /// Any valid adapter version.
    Any,
    /// Exact version (`=1.2.3` or `1.2.3`).
    Exact(SemVer),
    /// Caret-compatible version (`^1.2.3`): same major (or same minor for `0.x`).
    Compatible(SemVer),
    /// Minimum version (`>=1.2.3`).
    Minimum(SemVer),
}

impl VersionConstraint {
    /// Parses `any`, `*`, `=x.y.z`, `x.y.z`, `^x.y.z` or `>=x.y.z`.
    ///
    /// # Errors
    ///
    /// Returns [`RendererRuleError::MalformedMessage`] for malformed constraints.
    pub fn parse(raw: &str) -> Result<Self, RendererRuleError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || matches!(trimmed, "*" | "any") {
            return Ok(Self::Any);
        }
        if let Some(version) = trimmed.strip_prefix(">=") {
            return SemVer::parse(version)
                .map(Self::Minimum)
                .ok_or(RendererRuleError::MalformedMessage);
        }
        if let Some(version) = trimmed.strip_prefix('^') {
            return SemVer::parse(version)
                .map(Self::Compatible)
                .ok_or(RendererRuleError::MalformedMessage);
        }
        let version_part = trimmed.strip_prefix('=').unwrap_or(trimmed);
        SemVer::parse(version_part)
            .map(Self::Exact)
            .ok_or(RendererRuleError::MalformedMessage)
    }

    /// Returns true when `version` satisfies the constraint.
    #[must_use]
    pub fn matches(&self, version: &SemVer) -> bool {
        match self {
            Self::Any => true,
            Self::Exact(required) => version == required,
            Self::Minimum(required) => version >= required,
            Self::Compatible(required) => {
                if required.major == 0 {
                    version.major == 0 && version.minor == required.minor && version >= required
                } else {
                    version.major == required.major && version >= required
                }
            }
        }
    }
}

/// Adapter registration entry used for deterministic selection/reporting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterRegistration {
    /// Adapter name (wire `kebab-case`).
    pub name: String,
    /// Adapter semver.
    pub version: SemVer,
    /// Supported protocol major versions.
    pub protocol_versions: Vec<u32>,
}

/// Adapter registration/selection error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdapterSelectionError {
    /// A registration has an invalid name/version/protocol list.
    InvalidRegistration(String),
    /// Two registrations share the same adapter name.
    DuplicateRegistration(String),
    /// No adapter with the requested name is registered.
    UnknownAdapter(String),
    /// The adapter does not support the requested protocol version.
    UnsupportedProtocol {
        /// Adapter name.
        adapter: String,
        /// Requested protocol major.
        requested: u32,
        /// Supported protocol majors.
        supported: Vec<u32>,
    },
    /// The registered adapter version does not satisfy the requested constraint.
    VersionMismatch {
        /// Adapter name.
        adapter: String,
        /// Requested constraint.
        constraint: String,
        /// Available versions.
        available: Vec<String>,
    },
}

impl AdapterSelectionError {
    /// Stable renderer error code.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::UnsupportedProtocol { .. } => "protocol_unsupported",
            Self::InvalidRegistration(_) => "config_invalid",
            Self::DuplicateRegistration(_)
            | Self::UnknownAdapter(_)
            | Self::VersionMismatch { .. } => "renderer_stale_build",
        }
    }

    /// True when the error is infrastructure-shaped.
    #[must_use]
    pub const fn is_infrastructure(&self) -> bool {
        !matches!(self, Self::InvalidRegistration(_))
    }
}

impl fmt::Display for AdapterSelectionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRegistration(reason) => {
                write!(formatter, "invalid adapter registration: {reason}")
            }
            Self::DuplicateRegistration(name) => {
                write!(formatter, "duplicate adapter registration for `{name}`")
            }
            Self::UnknownAdapter(name) => write!(formatter, "adapter `{name}` is not registered"),
            Self::UnsupportedProtocol {
                adapter, requested, ..
            } => write!(
                formatter,
                "adapter `{adapter}` does not support protocol version {requested}"
            ),
            Self::VersionMismatch {
                adapter,
                constraint,
                ..
            } => write!(
                formatter,
                "adapter `{adapter}` version does not satisfy `{constraint}`"
            ),
        }
    }
}

/// Validates adapter registrations and returns a deterministic, name-sorted copy.
///
/// # Errors
///
/// Returns [`AdapterSelectionError::InvalidRegistration`] for malformed names/versions/protocol
/// lists and [`AdapterSelectionError::DuplicateRegistration`] for duplicate names.
pub fn normalize_registrations(
    registrations: &[AdapterRegistration],
) -> Result<Vec<AdapterRegistration>, AdapterSelectionError> {
    let mut sorted = registrations.to_vec();
    sorted.sort_by(|left, right| {
        left.name
            .cmp(&right.name)
            .then_with(|| left.version.cmp(&right.version))
    });
    let mut seen = std::collections::BTreeSet::new();
    for registration in &sorted {
        if registration.name.is_empty()
            || registration.name.len() > 64
            || !registration
                .name
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        {
            return Err(AdapterSelectionError::InvalidRegistration(
                "adapter name must be lowercase kebab-case".to_owned(),
            ));
        }
        if registration.protocol_versions.is_empty() || registration.protocol_versions.contains(&0)
        {
            return Err(AdapterSelectionError::InvalidRegistration(format!(
                "adapter `{}` has no valid supported protocol versions",
                registration.name
            )));
        }
        if !seen.insert(registration.name.clone()) {
            return Err(AdapterSelectionError::DuplicateRegistration(
                registration.name.clone(),
            ));
        }
    }
    Ok(sorted)
}

/// Deterministically selects one adapter registration by name, protocol version and version
/// constraint.
///
/// # Errors
///
/// Returns typed selection errors; unknown/stale adapters map to `renderer_stale_build` and
/// unsupported protocol to `protocol_unsupported` (both infrastructure).
pub fn select_adapter<'a>(
    registrations: &'a [AdapterRegistration],
    name: &str,
    protocol_version: u32,
    constraint: &VersionConstraint,
) -> Result<&'a AdapterRegistration, AdapterSelectionError> {
    let normalized = normalize_registrations(registrations)?;
    let Some(registration) = normalized.into_iter().find(|entry| entry.name == name) else {
        return Err(AdapterSelectionError::UnknownAdapter(name.to_owned()));
    };
    // Borrow from the original slice by matching name after normalization validated it.
    let original = registrations
        .iter()
        .find(|entry| entry.name == name)
        .ok_or_else(|| AdapterSelectionError::UnknownAdapter(name.to_owned()))?;
    if !registration.protocol_versions.contains(&protocol_version) {
        return Err(AdapterSelectionError::UnsupportedProtocol {
            adapter: name.to_owned(),
            requested: protocol_version,
            supported: registration.protocol_versions,
        });
    }
    if !constraint.matches(&registration.version) {
        return Err(AdapterSelectionError::VersionMismatch {
            adapter: name.to_owned(),
            constraint: format!("{constraint:?}"),
            available: vec![registration.version.to_string()],
        });
    }
    Ok(original)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_path_rules_reject_traversal_and_windows_hazards() {
        assert!(validate_relative_posix_path("variants/desktop/index.html", false).is_ok());
        assert!(validate_relative_posix_path(".", true).is_ok());
        assert_eq!(
            validate_relative_posix_path(".", false),
            Err(PathRuleError::CurrentDirectory)
        );
        assert_eq!(
            validate_relative_posix_path("", false),
            Err(PathRuleError::Empty)
        );
        for (path, expected) in [
            ("/abs", PathRuleError::Absolute),
            ("a/../b", PathRuleError::ParentTraversal),
            ("a/./b", PathRuleError::CurrentDirectory),
            ("a\\b", PathRuleError::Backslash),
            ("C:/x", PathRuleError::Colon),
            ("a\0b", PathRuleError::Nul),
            ("a\nb", PathRuleError::Control),
            ("a//b", PathRuleError::EmptySegment),
            ("a/", PathRuleError::TrailingSlash),
            ("dir/CON.txt", PathRuleError::ReservedName),
            ("dir/com1", PathRuleError::ReservedName),
            ("dir/file.", PathRuleError::ReservedName),
            ("dir/file ", PathRuleError::ReservedName),
        ] {
            assert_eq!(
                validate_relative_posix_path(path, false),
                Err(expected),
                "path {path:?}"
            );
        }
        assert_eq!(
            validate_relative_posix_path(&"a".repeat(MAX_PATH_BYTES + 1), false),
            Err(PathRuleError::TooLong)
        );
    }

    #[test]
    fn digest_and_artifact_verification() {
        let bytes = b"hello renderer";
        let digest = compute_artifact_digest(bytes);
        assert!(is_valid_sha256_wire(&digest.sha256));
        assert_eq!(digest.sha256.len(), SHA256_WIRE_LEN);
        assert_eq!(digest.size_bytes, bytes.len() as u64);
        assert!(
            verify_artifact_bytes(
                bytes,
                &ArtifactDigestExpectation {
                    sha256: &digest.sha256,
                    size_bytes: digest.size_bytes,
                }
            )
            .is_ok()
        );
        assert_eq!(
            verify_artifact_bytes(
                bytes,
                &ArtifactDigestExpectation {
                    sha256: "not-a-hash",
                    size_bytes: digest.size_bytes,
                }
            ),
            Err(ArtifactDigestError::InvalidHashFormat)
        );
        assert_eq!(
            verify_artifact_bytes(
                bytes,
                &ArtifactDigestExpectation {
                    sha256: &digest.sha256,
                    size_bytes: digest.size_bytes + 1,
                }
            ),
            Err(ArtifactDigestError::SizeMismatch {
                expected: digest.size_bytes + 1,
                actual: digest.size_bytes,
            })
        );
        let other = sha256_wire(b"other");
        assert!(matches!(
            verify_artifact_bytes(
                bytes,
                &ArtifactDigestExpectation {
                    sha256: &other,
                    size_bytes: digest.size_bytes,
                }
            ),
            Err(ArtifactDigestError::HashMismatch { .. })
        ));
    }

    #[test]
    fn limits_validate_caps_and_dotnet_address_space_lesson() {
        let defaults = RendererLimits::default();
        let caps = RendererLimitCaps::default();
        assert!(validate_render_limits(&defaults, &caps).is_ok());

        let mut low_address = defaults.clone();
        low_address.address_space_bytes = 256 * 1024 * 1024;
        let issues = validate_render_limits(&low_address, &caps).unwrap_err();
        assert!(
            issues
                .iter()
                .any(|issue| matches!(issue, LimitViolation::AddressSpaceTooLow { .. }))
        );

        let mut below_memory = defaults.clone();
        below_memory.memory_bytes = 2 * MIN_ADDRESS_SPACE_BYTES;
        below_memory.address_space_bytes = MIN_ADDRESS_SPACE_BYTES;
        assert!(
            validate_render_limits(&below_memory, &caps)
                .unwrap_err()
                .iter()
                .any(|issue| matches!(issue, LimitViolation::AddressSpaceBelowMemory { .. }))
        );

        let mut over_cap = defaults.clone();
        over_cap.wall_timeout_ms = caps.max_wall_timeout_ms + 1;
        over_cap.max_artifacts = 0;
        let issues = validate_render_limits(&over_cap, &caps).unwrap_err();
        assert!(issues.iter().any(|issue| matches!(
            issue,
            LimitViolation::AboveCap {
                path: "/wall_timeout_ms",
                ..
            }
        )));
        assert!(
            issues
                .iter()
                .any(|issue| matches!(issue, LimitViolation::Zero("/max_artifacts")))
        );

        let mut swapped = defaults;
        swapped.max_artifact_bytes = swapped.max_total_artifact_bytes + 1;
        assert!(
            validate_render_limits(&swapped, &caps)
                .unwrap_err()
                .iter()
                .any(|issue| matches!(issue, LimitViolation::ArtifactExceedsTotal))
        );
    }

    #[test]
    fn error_classification_table_matches_contract() {
        let task_codes = [
            RendererErrorKind::BuildFailed,
            RendererErrorKind::ConfigInvalid,
            RendererErrorKind::ValidationFailed,
        ];
        for code in RendererErrorKind::ALL {
            let expected = if task_codes.contains(code) {
                RendererFailureClass::Task
            } else {
                RendererFailureClass::Infrastructure
            };
            assert_eq!(code.classification(), expected, "{code:?}");
            assert_eq!(RendererErrorKind::parse(code.as_str()), Some(*code));
            assert!(validate_error_classification(*code, expected).is_ok());
            let mismatch = if expected == RendererFailureClass::Task {
                RendererFailureClass::Infrastructure
            } else {
                RendererFailureClass::Task
            };
            let error = validate_error_classification(*code, mismatch).unwrap_err();
            assert_eq!(error.code(), "protocol_error");
            assert!(error.is_infrastructure());
        }
        assert!(RendererErrorKind::parse("unknown_code").is_none());
        assert_eq!(
            RendererErrorKind::RendererStaleBuild.as_str(),
            "renderer_stale_build"
        );
    }

    #[test]
    fn protocol_version_requires_exact_v1_support() {
        assert!(validate_protocol_compatibility(1, &[1]).is_ok());
        assert!(validate_protocol_compatibility(1, &[1, 2]).is_ok());
        assert_eq!(
            validate_protocol_compatibility(2, &[1]),
            Err(RendererRuleError::UnsupportedProtocol {
                requested: 2,
                supported: vec![1],
            })
        );
        assert_eq!(
            validate_protocol_compatibility(1, &[]),
            Err(RendererRuleError::UnsupportedProtocol {
                requested: 1,
                supported: Vec::new(),
            })
        );
        assert_eq!(
            validate_protocol_compatibility(2, &[1]).unwrap_err().code(),
            "protocol_unsupported"
        );
        assert_eq!(
            AdapterMessageType::from_tag("progress"),
            AdapterMessageType::Progress
        );
        assert!(AdapterMessageType::from_tag("result").is_terminal());
        assert!(!AdapterMessageType::from_tag("future").is_terminal());
        assert_eq!(
            AdapterMessageType::from_tag("future"),
            AdapterMessageType::Unknown
        );
    }

    #[test]
    fn output_budget_caps_consumption_without_overflow() {
        let mut budget = OutputBudget::new(10);
        assert!(budget.consume(4));
        assert!(budget.consume(6));
        assert_eq!(budget.used(), 10);
        assert!(!budget.consume(1));
        assert_eq!(budget.used(), 10);
        let mut huge = OutputBudget::new(u64::MAX);
        assert!(huge.consume(u64::MAX - 1));
        assert!(!huge.consume(2));
        assert_eq!(huge.used(), u64::MAX - 1);
    }

    fn sample_limits() -> RendererLimits {
        RendererLimits::default()
    }

    fn sample_request_variants() -> Vec<RequestVariantRule> {
        vec![RequestVariantRule {
            id: "desktop".to_owned(),
            name: "Desktop".to_owned(),
            viewport: ViewportRule {
                width: 1440,
                height: 900,
                device_scale_factor: 1.0,
            },
            route: Some("/".to_owned()),
        }]
    }

    fn sample_rules() -> ManifestRules {
        let sha = sha256_wire(b"<html></html>");
        ManifestRules {
            manifest_version: MANIFEST_VERSION,
            request_id: "req-1".to_owned(),
            adapter_name: "static-html".to_owned(),
            adapter_version: "0.1.0".to_owned(),
            adapter_protocol_version: 1,
            source_commit: "abc123".to_owned(),
            variants: vec![ManifestVariantRule {
                id: "desktop".to_owned(),
                name: "Desktop".to_owned(),
                viewport: ViewportRule {
                    width: 1440,
                    height: 900,
                    device_scale_factor: 1.0,
                },
                route: Some("/".to_owned()),
                preview_path: "variants/desktop/index.html".to_owned(),
                screenshot_path: None,
                artifact_paths: vec!["variants/desktop/index.html".to_owned()],
            }],
            artifacts: vec![ManifestArtifactRule {
                path: "variants/desktop/index.html".to_owned(),
                kind: "preview_html".to_owned(),
                mime: "text/html".to_owned(),
                sha256: sha,
                size_bytes: 13,
                variant_id: Some("desktop".to_owned()),
            }],
        }
    }

    #[test]
    fn manifest_rules_accept_preview_only_and_reject_violations() {
        let limits = sample_limits();
        let variants = sample_request_variants();
        let request = ManifestRequestRules {
            request_id: "req-1",
            adapter_name: "static-html",
            source_commit: "abc123",
            validate_action: false,
            variants: &variants,
            limits: &limits,
        };
        let manifest = sample_rules();
        assert!(validate_manifest_rules(&manifest, &request).is_ok());

        let mut wrong_order = manifest.clone();
        wrong_order.variants[0].id = "other".to_owned();
        assert!(validate_manifest_rules(&wrong_order, &request).is_err());

        let mut wrong_viewport = manifest.clone();
        wrong_viewport.variants[0].viewport.width = 1024;
        assert!(validate_manifest_rules(&wrong_viewport, &request).is_err());

        let mut traversal = manifest.clone();
        traversal.artifacts[0].path = "../escape.html".to_owned();
        let error = validate_manifest_rules(&traversal, &request).unwrap_err();
        match error {
            RendererRuleError::ManifestInvalid { violations } => {
                assert!(
                    violations
                        .iter()
                        .any(|issue| issue.path == "/artifacts/0/path")
                );
            }
            other => panic!("unexpected error: {other:?}"),
        }

        let mut duplicate = manifest.clone();
        duplicate.artifacts.push(duplicate.artifacts[0].clone());
        assert!(validate_manifest_rules(&duplicate, &request).is_err());

        let mut bad_hash = manifest.clone();
        bad_hash.artifacts[0].sha256 = "sha256:xyz".to_owned();
        assert!(validate_manifest_rules(&bad_hash, &request).is_err());

        let mut bad_mime = manifest.clone();
        bad_mime.artifacts[0].mime = "text/css".to_owned();
        assert!(validate_manifest_rules(&bad_mime, &request).is_err());

        let mut undeclared = manifest.clone();
        undeclared.artifacts.clear();
        assert!(validate_manifest_rules(&undeclared, &request).is_err());

        let validate_manifest = undeclared;
        let validate_request = ManifestRequestRules {
            validate_action: true,
            ..request
        };
        assert!(validate_manifest_rules(&validate_manifest, &validate_request).is_ok());

        let mut too_many = manifest.clone();
        for index in 0..3 {
            let mut extra = too_many.artifacts[0].clone();
            extra.path = format!("variants/desktop/extra{index}.html");
            too_many.artifacts.push(extra);
        }
        let mut tiny_limits = limits.clone();
        tiny_limits.max_artifacts = 2;
        let tiny_request = ManifestRequestRules {
            limits: &tiny_limits,
            ..request
        };
        assert!(validate_manifest_rules(&too_many, &tiny_request).is_err());

        let mut screenshot = manifest.clone();
        screenshot.variants[0].screenshot_path = Some("artifacts/desktop.png".to_owned());
        assert!(validate_manifest_rules(&screenshot, &request).is_err());
        let mut with_png = sample_rules();
        with_png.artifacts.push(ManifestArtifactRule {
            path: "artifacts/desktop.png".to_owned(),
            kind: "screenshot".to_owned(),
            mime: "image/png".to_owned(),
            sha256: sha256_wire(b"png"),
            size_bytes: 3,
            variant_id: Some("desktop".to_owned()),
        });
        with_png.variants[0].screenshot_path = Some("artifacts/desktop.png".to_owned());
        with_png.variants[0]
            .artifact_paths
            .push("artifacts/desktop.png".to_owned());
        assert!(validate_manifest_rules(&with_png, &request).is_ok());

        let mut bad_validate_request = validate_manifest.clone();
        bad_validate_request.manifest_version = 2;
        assert!(validate_manifest_rules(&bad_validate_request, &validate_request).is_err());
        let fresh_validate_manifest = sample_rules();
        assert!(validate_manifest_rules(&fresh_validate_manifest, &validate_request).is_ok());

        let mut bad_variant_id = manifest;
        bad_variant_id.artifacts[0].variant_id = Some("missing".to_owned());
        assert!(validate_manifest_rules(&bad_variant_id, &request).is_err());
    }

    #[test]
    fn sandbox_policy_enforces_security_boundary_and_lessons() {
        let mut base = SandboxPolicyCheck {
            mode: SandboxModeRule::Bubblewrap,
            security_boundary: true,
            dev_only: false,
            network_disabled: true,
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
            nproc_limit: None,
            limits: RendererLimits::default(),
        };
        assert!(validate_sandbox_policy(&base).is_ok());

        let process = SandboxPolicyCheck {
            mode: SandboxModeRule::Process,
            security_boundary: false,
            dev_only: true,
            ..base.clone()
        };
        assert!(validate_sandbox_policy(&process).is_ok());

        let mut process_claiming_boundary = process.clone();
        process_claiming_boundary.security_boundary = true;
        process_claiming_boundary.dev_only = false;
        let issues = validate_sandbox_policy(&process_claiming_boundary).unwrap_err();
        assert!(issues.contains(&SandboxViolation::ProcessModeNotDevOnly));
        assert!(issues.contains(&SandboxViolation::ProcessModeClaimsSecurityBoundary));

        base.security_boundary = false;
        base.network_disabled = false;
        base.loopback_isolated = false;
        base.source_read_only = false;
        base.output_writable = false;
        base.host_home_exposed = true;
        base.docker_socket_exposed = true;
        base.ssh_agent_exposed = true;
        base.nproc_limit = Some(64);
        base.env_keys.push("DATABASE_URL".to_owned());
        base.env_keys.push("ATRIUM_WORKER_TOKEN".to_owned());
        let issues = validate_sandbox_policy(&base).unwrap_err();
        for expected in [
            SandboxViolation::SandboxModeNotSecurityBoundary,
            SandboxViolation::NetworkEnabled,
            SandboxViolation::LoopbackNotIsolated,
            SandboxViolation::SourceNotReadOnly,
            SandboxViolation::OutputNotWritable,
            SandboxViolation::HostHomeExposed,
            SandboxViolation::DockerSocketExposed,
            SandboxViolation::SshAgentExposed,
            SandboxViolation::LowNprocLimit(64),
            SandboxViolation::DangerousEnvKey("DATABASE_URL".to_owned()),
            SandboxViolation::DangerousEnvKey("ATRIUM_WORKER_TOKEN".to_owned()),
        ] {
            assert!(
                issues.contains(&expected),
                "missing {expected:?} in {issues:?}"
            );
        }
        assert_eq!(MIN_RLIMIT_NPROC, 4096);
    }

    #[test]
    fn env_guards_and_snapshot_exclusions() {
        assert!(
            validate_adapter_env_guards([
                ("DOTNET_ADD_GLOBAL_TOOLS_TO_PATH", "false"),
                ("PATH", "/usr/bin"),
            ])
            .is_ok()
        );
        assert!(validate_adapter_env_guards([("PATH", "/usr/bin")]).is_err());
        assert!(
            validate_adapter_env_guards([
                ("DOTNET_ADD_GLOBAL_TOOLS_TO_PATH", "false"),
                ("SSH_AUTH_SOCK", "/tmp/agent.sock"),
            ])
            .is_err()
        );
        assert!(
            validate_adapter_env_guards([("DOTNET_ADD_GLOBAL_TOOLS_TO_PATH", "true"),]).is_err()
        );

        for excluded in [
            ".git/config",
            "web/.env",
            ".env.local",
            "config/server.pem",
            "keys/id_rsa",
            ".ssh/id_ed25519",
            "credentials.json",
            ".npmrc",
            "certs/site.crt",
            ".docker/config.json",
        ] {
            assert!(
                is_excluded_snapshot_path(excluded),
                "{excluded} should be excluded"
            );
        }
        for kept in [
            "index.html",
            "styles/site.css",
            "assets/logo.svg",
            "src/environment.rs",
            "README.md",
        ] {
            assert!(!is_excluded_snapshot_path(kept), "{kept} should be kept");
        }
    }

    #[test]
    fn adapter_registration_selection_is_deterministic_and_stale_typed() {
        let registrations = vec![
            AdapterRegistration {
                name: "playwright-web".to_owned(),
                version: SemVer::parse("0.2.0").unwrap(),
                protocol_versions: vec![1],
            },
            AdapterRegistration {
                name: "static-html".to_owned(),
                version: SemVer::parse("0.1.0").unwrap(),
                protocol_versions: vec![1],
            },
        ];
        let normalized = normalize_registrations(&registrations).unwrap();
        assert_eq!(normalized[0].name, "playwright-web");
        assert_eq!(normalized[1].name, "static-html");

        let selected = select_adapter(
            &registrations,
            "static-html",
            1,
            &VersionConstraint::parse("^0.1.0").unwrap(),
        )
        .unwrap();
        assert_eq!(selected.name, "static-html");

        assert!(matches!(
            select_adapter(
                &registrations,
                "static-html",
                1,
                &VersionConstraint::parse("0.2.0").unwrap()
            ),
            Err(AdapterSelectionError::VersionMismatch { .. })
        ));
        assert!(matches!(
            select_adapter(&registrations, "static-html", 2, &VersionConstraint::Any),
            Err(AdapterSelectionError::UnsupportedProtocol { .. })
        ));
        assert!(matches!(
            select_adapter(&registrations, "missing", 1, &VersionConstraint::Any),
            Err(AdapterSelectionError::UnknownAdapter(_))
        ));
        assert_eq!(
            AdapterSelectionError::UnknownAdapter("x".to_owned()).code(),
            "renderer_stale_build"
        );
        assert_eq!(
            AdapterSelectionError::UnsupportedProtocol {
                adapter: "x".to_owned(),
                requested: 2,
                supported: vec![1],
            }
            .code(),
            "protocol_unsupported"
        );

        let duplicate = vec![registrations[1].clone(), registrations[1].clone()];
        assert!(matches!(
            normalize_registrations(&duplicate),
            Err(AdapterSelectionError::DuplicateRegistration(_))
        ));

        let mut bad = registrations;
        bad.push(AdapterRegistration {
            name: "Bad Name".to_owned(),
            version: SemVer::parse("0.1.0").unwrap(),
            protocol_versions: vec![1],
        });
        assert!(matches!(
            normalize_registrations(&bad),
            Err(AdapterSelectionError::InvalidRegistration(_))
        ));

        assert!(SemVer::parse("01.2.3").is_none());
        assert!(SemVer::parse("1.2").is_none());
        let compatible = VersionConstraint::parse("^1.2.3").unwrap();
        assert!(compatible.matches(&SemVer::parse("1.9.0").unwrap()));
        assert!(!compatible.matches(&SemVer::parse("2.0.0").unwrap()));
        let zero = VersionConstraint::parse("^0.2.3").unwrap();
        assert!(zero.matches(&SemVer::parse("0.2.9").unwrap()));
        assert!(!zero.matches(&SemVer::parse("0.3.0").unwrap()));
        let minimum = VersionConstraint::parse(">=0.2.0").unwrap();
        assert!(minimum.matches(&SemVer::parse("0.2.0").unwrap()));
        assert!(!minimum.matches(&SemVer::parse("0.1.9").unwrap()));
        assert_eq!(
            VersionConstraint::parse("~bad"),
            Err(RendererRuleError::MalformedMessage)
        );
    }

    #[test]
    fn semver_validation_matches_manifest_rules() {
        assert!(is_semver("0.1.0").is_some());
        assert!(is_semver("1.2").is_none());
        let mut manifest = sample_rules();
        manifest.adapter_version = "not-semver".to_owned();
        let limits = sample_limits();
        let variants = sample_request_variants();
        let request = ManifestRequestRules {
            request_id: "req-1",
            adapter_name: "static-html",
            source_commit: "abc123",
            validate_action: false,
            variants: &variants,
            limits: &limits,
        };
        assert!(validate_manifest_rules(&manifest, &request).is_err());
    }
}
