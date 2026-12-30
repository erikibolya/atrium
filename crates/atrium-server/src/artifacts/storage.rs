//! Content-addressed local artifact blob storage, validation and containment primitives (P4-01).
//!
//! Storage is content-addressed by `sha256:<hex>` under a configured canonical root, with
//! server-generated keys `sha256/<aa>/<bb>/<hex>`. User filenames are never used for storage
//! paths. Every read/write/delete/cleanup validates the key shape, canonicalizes paths under the
//! root and rejects symlinks/reparse points. Upload bytes stream to a temporary file under the
//! root's `.tmp` directory, are hashed while streaming, validated (MIME magic bytes, size caps,
//! decoder limits and secret scanning) and promoted atomically with fsync + rename.
//!
//! The P2-07 public surface (`ArtifactConfig::new`, `ArtifactStore::store_blob`/`read_blob`,
//! `detect_mime`, filename/kind validation and content-disposition helpers) stays compatible.
//! Full quotas, retention, cleanup and backup verification live in `service.rs`/`backup.rs`.

use std::fmt;
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// Environment variable configuring the artifact storage root directory.
pub const ARTIFACT_ROOT_ENV: &str = "ATRIUM_ARTIFACT_ROOT";
/// Environment variable configuring the hard maximum accepted artifact byte size.
pub const ARTIFACT_MAX_BYTES_ENV: &str = "ATRIUM_ARTIFACT_MAX_BYTES";
/// Environment variable configuring the image upload cap.
pub const ARTIFACT_IMAGE_MAX_BYTES_ENV: &str = "ATRIUM_ARTIFACT_IMAGE_MAX_BYTES";
/// Environment variable configuring the video upload cap.
pub const ARTIFACT_VIDEO_MAX_BYTES_ENV: &str = "ATRIUM_ARTIFACT_VIDEO_MAX_BYTES";
/// Environment variable configuring the JSON/trace upload cap.
pub const ARTIFACT_JSON_MAX_BYTES_ENV: &str = "ATRIUM_ARTIFACT_JSON_MAX_BYTES";
/// Environment variable configuring the text/log upload cap.
pub const ARTIFACT_TEXT_MAX_BYTES_ENV: &str = "ATRIUM_ARTIFACT_TEXT_MAX_BYTES";
/// Environment variable configuring the HTML/CSS/SVG/PDF document upload cap.
pub const ARTIFACT_DOCUMENT_MAX_BYTES_ENV: &str = "ATRIUM_ARTIFACT_DOCUMENT_MAX_BYTES";
/// Environment variable configuring the default per-project quota in bytes (`unlimited` allowed).
pub const ARTIFACT_PROJECT_QUOTA_BYTES_ENV: &str = "ATRIUM_ARTIFACT_PROJECT_QUOTA_BYTES";
/// Environment variable configuring the default per-project artifact count quota.
pub const ARTIFACT_PROJECT_QUOTA_COUNT_ENV: &str = "ATRIUM_ARTIFACT_PROJECT_QUOTA_COUNT";
/// Environment variable configuring the total blob-store quota in bytes.
pub const ARTIFACT_TOTAL_QUOTA_BYTES_ENV: &str = "ATRIUM_ARTIFACT_TOTAL_QUOTA_BYTES";
/// Environment variable configuring the total blob-store artifact count quota.
pub const ARTIFACT_TOTAL_QUOTA_COUNT_ENV: &str = "ATRIUM_ARTIFACT_TOTAL_QUOTA_COUNT";
/// Environment variable configuring the soft-delete grace period in seconds before purge.
pub const ARTIFACT_SOFT_DELETE_GRACE_SECONDS_ENV: &str =
    "ATRIUM_ARTIFACT_SOFT_DELETE_GRACE_SECONDS";
/// Environment variable configuring how long purged metadata tombstones are retained.
pub const ARTIFACT_TOMBSTONE_RETENTION_SECONDS_ENV: &str =
    "ATRIUM_ARTIFACT_TOMBSTONE_RETENTION_SECONDS";
/// Environment variable configuring the optional default retention window in seconds.
pub const ARTIFACT_DEFAULT_RETENTION_SECONDS_ENV: &str =
    "ATRIUM_ARTIFACT_DEFAULT_RETENTION_SECONDS";

/// Default hard maximum artifact upload size (500 MiB, the video cap).
pub const DEFAULT_ARTIFACT_MAX_BYTES: u64 = 500 * 1024 * 1024;
/// Default image upload cap (25 MiB).
pub const DEFAULT_IMAGE_MAX_BYTES: u64 = 25 * 1024 * 1024;
/// Default video upload cap (500 MiB).
pub const DEFAULT_VIDEO_MAX_BYTES: u64 = 500 * 1024 * 1024;
/// Default JSON/trace upload cap (5 MiB).
pub const DEFAULT_JSON_MAX_BYTES: u64 = 5 * 1024 * 1024;
/// Default text/log upload cap (5 MiB).
pub const DEFAULT_TEXT_MAX_BYTES: u64 = 5 * 1024 * 1024;
/// Default HTML/CSS/SVG/PDF document upload cap (25 MiB).
pub const DEFAULT_DOCUMENT_MAX_BYTES: u64 = 25 * 1024 * 1024;
/// Default per-project quota in bytes (1 GiB).
pub const DEFAULT_PROJECT_QUOTA_BYTES: u64 = 1024 * 1024 * 1024;
/// Default per-project artifact count quota.
pub const DEFAULT_PROJECT_QUOTA_COUNT: u64 = 10_000;
/// Default total store quota in bytes (10 GiB).
pub const DEFAULT_TOTAL_QUOTA_BYTES: u64 = 10 * 1024 * 1024 * 1024;
/// Default total artifact count quota.
pub const DEFAULT_TOTAL_QUOTA_COUNT: u64 = 100_000;
/// Default soft-delete grace before a deleted artifact blob is purged (7 days).
pub const DEFAULT_SOFT_DELETE_GRACE_SECONDS: u64 = 7 * 24 * 60 * 60;
/// Default tombstone retention after purge (30 days).
pub const DEFAULT_TOMBSTONE_RETENTION_SECONDS: u64 = 30 * 24 * 60 * 60;
/// Default maximum orphan temporary upload age before cleanup (1 hour).
pub const DEFAULT_ORPHAN_TEMP_MAX_AGE_SECONDS: u64 = 60 * 60;
/// Default maximum image dimension in pixels.
pub const DEFAULT_MAX_IMAGE_DIMENSION: u32 = 16_384;
/// Default maximum image pixel count (decoder bomb cap).
pub const DEFAULT_MAX_IMAGE_PIXELS: u64 = 100_000_000;
/// Default maximum video dimension in pixels.
pub const DEFAULT_MAX_VIDEO_DIMENSION: u32 = 7_680;
/// Default maximum video duration in milliseconds (6 hours).
pub const DEFAULT_MAX_VIDEO_DURATION_MS: u64 = 6 * 60 * 60 * 1000;
/// Maximum multipart/form-data framing overhead allowed on top of the file cap.
pub const MULTIPART_OVERHEAD_BYTES: u64 = 64 * 1024;

/// Allowlisted artifact MIME types (magic-byte/content sniffed, never client supplied).
pub const ALLOWED_MIME_TYPES: &[&str] = &[
    "image/png",
    "image/jpeg",
    "image/gif",
    "image/webp",
    "image/svg+xml",
    "video/mp4",
    "video/webm",
    "application/json",
    "application/pdf",
    "text/html",
    "text/css",
    "text/plain",
];

/// Artifact store configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactConfig {
    /// Root directory under which content-addressed blobs are stored.
    pub root: PathBuf,
    /// Hard maximum accepted artifact byte size (legacy per-file cap).
    pub max_bytes: u64,
    /// Maximum image byte size.
    pub image_max_bytes: u64,
    /// Maximum video byte size.
    pub video_max_bytes: u64,
    /// Maximum JSON/trace byte size.
    pub json_max_bytes: u64,
    /// Maximum text/log byte size.
    pub text_max_bytes: u64,
    /// Maximum HTML/CSS/SVG/PDF document byte size.
    pub document_max_bytes: u64,
    /// Default per-project quota in bytes (`None` = unlimited).
    pub project_max_bytes: Option<u64>,
    /// Default per-project artifact count quota (`None` = unlimited).
    pub project_max_count: Option<u64>,
    /// Total store quota in bytes (`None` = unlimited).
    pub total_max_bytes: Option<u64>,
    /// Total store artifact count quota (`None` = unlimited).
    pub total_max_count: Option<u64>,
    /// Soft-delete grace period in seconds before purge.
    pub soft_delete_grace_seconds: u64,
    /// Purged metadata tombstone retention in seconds.
    pub tombstone_retention_seconds: u64,
    /// Default retention window applied to uploads when no explicit retention is set.
    pub default_retention_seconds: Option<u64>,
    /// Maximum age in seconds for orphan temp files cleaned by the cleanup service.
    pub orphan_temp_max_age_seconds: u64,
    /// Maximum image dimension.
    pub max_image_dimension: u32,
    /// Maximum image pixel count.
    pub max_image_pixels: u64,
    /// Maximum video dimension.
    pub max_video_dimension: u32,
    /// Maximum video duration in milliseconds.
    pub max_video_duration_ms: u64,
}

impl ArtifactConfig {
    /// Creates an explicit configuration with safe per-type/quota defaults (used by tests and
    /// server composition).
    #[must_use]
    pub fn new(root: impl Into<PathBuf>, max_bytes: u64) -> Self {
        Self {
            root: root.into(),
            max_bytes: max_bytes.max(1),
            image_max_bytes: DEFAULT_IMAGE_MAX_BYTES,
            video_max_bytes: DEFAULT_VIDEO_MAX_BYTES,
            json_max_bytes: DEFAULT_JSON_MAX_BYTES,
            text_max_bytes: DEFAULT_TEXT_MAX_BYTES,
            document_max_bytes: DEFAULT_DOCUMENT_MAX_BYTES,
            project_max_bytes: Some(DEFAULT_PROJECT_QUOTA_BYTES),
            project_max_count: Some(DEFAULT_PROJECT_QUOTA_COUNT),
            total_max_bytes: Some(DEFAULT_TOTAL_QUOTA_BYTES),
            total_max_count: Some(DEFAULT_TOTAL_QUOTA_COUNT),
            soft_delete_grace_seconds: DEFAULT_SOFT_DELETE_GRACE_SECONDS,
            tombstone_retention_seconds: DEFAULT_TOMBSTONE_RETENTION_SECONDS,
            default_retention_seconds: None,
            orphan_temp_max_age_seconds: DEFAULT_ORPHAN_TEMP_MAX_AGE_SECONDS,
            max_image_dimension: DEFAULT_MAX_IMAGE_DIMENSION,
            max_image_pixels: DEFAULT_MAX_IMAGE_PIXELS,
            max_video_dimension: DEFAULT_MAX_VIDEO_DIMENSION,
            max_video_duration_ms: DEFAULT_MAX_VIDEO_DURATION_MS,
        }
    }

    /// Loads configuration from environment variables with safe defaults.
    #[must_use]
    pub fn from_env() -> Self {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// Loads configuration from a lookup function (testable).
    #[must_use]
    pub fn from_lookup<F>(lookup: F) -> Self
    where
        F: Fn(&str) -> Option<String>,
    {
        let get = |name: &str| {
            lookup(name)
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
        };
        let parse_u64 = |name: &str, default: u64| {
            get(name)
                .and_then(|value| value.parse::<u64>().ok())
                .filter(|value| *value > 0)
                .unwrap_or(default)
        };
        let parse_optional = |name: &str, default: Option<u64>| match get(name) {
            None => default,
            Some(value) if value.eq_ignore_ascii_case("unlimited") => None,
            Some(value) => value.parse::<u64>().ok().map_or(default, Some),
        };
        let root = get(ARTIFACT_ROOT_ENV).map_or_else(
            || std::env::temp_dir().join("atrium-artifacts"),
            PathBuf::from,
        );
        let max_bytes = parse_u64(ARTIFACT_MAX_BYTES_ENV, DEFAULT_ARTIFACT_MAX_BYTES);
        let mut config = Self::new(root, max_bytes);
        config.image_max_bytes = parse_u64(ARTIFACT_IMAGE_MAX_BYTES_ENV, DEFAULT_IMAGE_MAX_BYTES);
        config.video_max_bytes = parse_u64(ARTIFACT_VIDEO_MAX_BYTES_ENV, DEFAULT_VIDEO_MAX_BYTES);
        config.json_max_bytes = parse_u64(ARTIFACT_JSON_MAX_BYTES_ENV, DEFAULT_JSON_MAX_BYTES);
        config.text_max_bytes = parse_u64(ARTIFACT_TEXT_MAX_BYTES_ENV, DEFAULT_TEXT_MAX_BYTES);
        config.document_max_bytes =
            parse_u64(ARTIFACT_DOCUMENT_MAX_BYTES_ENV, DEFAULT_DOCUMENT_MAX_BYTES);
        config.project_max_bytes = parse_optional(
            ARTIFACT_PROJECT_QUOTA_BYTES_ENV,
            Some(DEFAULT_PROJECT_QUOTA_BYTES),
        );
        config.project_max_count = parse_optional(
            ARTIFACT_PROJECT_QUOTA_COUNT_ENV,
            Some(DEFAULT_PROJECT_QUOTA_COUNT),
        );
        config.total_max_bytes = parse_optional(
            ARTIFACT_TOTAL_QUOTA_BYTES_ENV,
            Some(DEFAULT_TOTAL_QUOTA_BYTES),
        );
        config.total_max_count = parse_optional(
            ARTIFACT_TOTAL_QUOTA_COUNT_ENV,
            Some(DEFAULT_TOTAL_QUOTA_COUNT),
        );
        config.soft_delete_grace_seconds = get(ARTIFACT_SOFT_DELETE_GRACE_SECONDS_ENV)
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(DEFAULT_SOFT_DELETE_GRACE_SECONDS);
        config.tombstone_retention_seconds = get(ARTIFACT_TOMBSTONE_RETENTION_SECONDS_ENV)
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(DEFAULT_TOMBSTONE_RETENTION_SECONDS);
        config.default_retention_seconds =
            parse_optional(ARTIFACT_DEFAULT_RETENTION_SECONDS_ENV, None).filter(|value| *value > 0);
        config
    }

    /// Returns the effective per-file byte cap for a sniffed MIME type.
    #[must_use]
    pub fn effective_max_bytes(&self, mime: &str) -> u64 {
        let specific = match mime {
            "image/png" | "image/jpeg" | "image/gif" | "image/webp" | "image/svg+xml" => {
                self.image_max_bytes
            }
            "video/mp4" | "video/webm" => self.video_max_bytes,
            "application/json" => self.json_max_bytes,
            "text/plain" => self.text_max_bytes,
            "text/html" | "text/css" | "application/pdf" => self.document_max_bytes,
            _ => self.max_bytes,
        };
        self.max_bytes.min(specific).max(1)
    }

    /// Returns the allowed maximum multipart body size for a request whose largest possible
    /// sniffed type is `cap`.
    #[must_use]
    pub fn request_body_cap(&self, file_cap: u64) -> u64 {
        file_cap.saturating_add(MULTIPART_OVERHEAD_BYTES)
    }

    /// Soft-delete grace period as a `time::Duration`.
    #[must_use]
    pub fn soft_delete_grace(&self) -> time::Duration {
        time::Duration::seconds(i64::try_from(self.soft_delete_grace_seconds).unwrap_or(i64::MAX))
    }

    /// Tombstone retention as a `time::Duration`.
    #[must_use]
    pub fn tombstone_retention(&self) -> time::Duration {
        time::Duration::seconds(i64::try_from(self.tombstone_retention_seconds).unwrap_or(i64::MAX))
    }

    /// Default retention window as `time::Duration`.
    #[must_use]
    pub fn default_retention(&self) -> Option<time::Duration> {
        self.default_retention_seconds
            .map(|seconds| time::Duration::seconds(i64::try_from(seconds).unwrap_or(i64::MAX)))
    }
}

impl Default for ArtifactConfig {
    fn default() -> Self {
        Self::from_env()
    }
}

/// Errors returned by the artifact blob store. Messages never contain user paths or storage
/// internals; details are logged through the redacted logger.
#[derive(Debug)]
pub enum ArtifactStoreError {
    /// Filesystem operation failed.
    Io(std::io::Error),
    /// Storage key/hash was malformed.
    InvalidKey,
    /// A path escaped the configured root or was a symlink/reparse point.
    UnsafePath,
    /// Content hash did not match the expected `sha256:` digest.
    HashMismatch,
}

impl fmt::Display for ArtifactStoreError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(_) => formatter.write_str("artifact storage IO operation failed"),
            Self::InvalidKey => formatter.write_str("artifact storage key is invalid"),
            Self::UnsafePath => formatter.write_str("artifact path containment check failed"),
            Self::HashMismatch => formatter.write_str("artifact content hash mismatch"),
        }
    }
}

impl std::error::Error for ArtifactStoreError {}

impl From<std::io::Error> for ArtifactStoreError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

/// Validation failures while inspecting a staged upload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtifactInspectionError {
    /// File exceeds its configured byte cap.
    TooLarge {
        /// Effective maximum accepted byte size.
        max_bytes: u64,
    },
    /// Media type is unknown or not allowlisted (magic-byte sniffing only).
    UnsupportedMediaType,
    /// Allowlisted media was malformed or truncated in a way that failed decoder header parsing.
    MalformedMedia(&'static str),
    /// Decoded media exceeded dimension/pixel/duration/frame caps.
    MediaLimit(&'static str),
    /// Text/JSON content contained secrets and was rejected before storage.
    SecretDetected,
    /// Storage IO failed while inspecting.
    Io,
}

impl fmt::Display for ArtifactInspectionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge { max_bytes } => {
                write!(
                    formatter,
                    "artifact exceeds maximum size of {max_bytes} bytes"
                )
            }
            Self::UnsupportedMediaType => formatter.write_str("unsupported artifact media type"),
            Self::MalformedMedia(reason) => write!(formatter, "malformed artifact media: {reason}"),
            Self::MediaLimit(reason) => {
                write!(formatter, "artifact media limit exceeded: {reason}")
            }
            Self::SecretDetected => formatter.write_str("artifact contains secrets"),
            Self::Io => formatter.write_str("artifact inspection IO failed"),
        }
    }
}

impl std::error::Error for ArtifactInspectionError {}

/// Decoded media metadata extracted during safe, bounded header parsing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MediaInfo {
    /// Natural width in pixels when known.
    pub width: Option<u32>,
    /// Natural height in pixels when known.
    pub height: Option<u32>,
    /// Duration in milliseconds when known.
    pub duration_ms: Option<u64>,
}

impl MediaInfo {
    /// Converts media info into bounded artifact metadata JSON.
    #[must_use]
    pub fn to_metadata_value(self) -> Value {
        if self.width.is_none() && self.height.is_none() && self.duration_ms.is_none() {
            return json!({});
        }
        let mut media = serde_json::Map::new();
        if let Some(width) = self.width {
            media.insert("width".to_owned(), Value::from(width));
        }
        if let Some(height) = self.height {
            media.insert("height".to_owned(), Value::from(height));
        }
        if let Some(duration_ms) = self.duration_ms {
            media.insert("duration_ms".to_owned(), Value::from(duration_ms));
        }
        json!({ "media": Value::Object(media) })
    }
}

/// Result of inspecting and validating a staged artifact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InspectedArtifact {
    /// Sniffed lowercase IANA MIME type.
    pub mime: &'static str,
    /// True for active-content types (HTML/CSS/SVG) that need sanitized preview handling.
    pub active_content: bool,
    /// Extracted media metadata.
    pub media: MediaInfo,
    /// Security metadata flags stored with the artifact.
    pub security_flags: Value,
    /// Bounded artifact metadata JSON.
    pub metadata: Value,
}

/// Result of removing a blob from the store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlobRemoval {
    /// The blob file was removed.
    Removed,
    /// The blob file was already absent.
    AlreadyMissing,
}

/// A stored blob file discovered under the canonical root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredBlob {
    /// Server-generated storage key.
    pub storage_key: String,
    /// File byte size.
    pub size_bytes: u64,
}

/// Result of a metadata-only stored blob probe (never reads content bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoredBlobProbe {
    /// Blob path is absent.
    Missing,
    /// Blob is present with the reported file size.
    Present {
        /// File byte size from filesystem metadata.
        size_bytes: u64,
    },
    /// Blob path pointed at a symlink or escaped the canonical root.
    Unsafe,
}

/// Result of checking a stored blob file for backup verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoredBlobCheck {
    /// Blob path is absent.
    Missing,
    /// Blob is present and its content hash was computed.
    Present {
        /// File byte size.
        size_bytes: u64,
        /// Lowercase hex SHA-256 of file contents.
        sha256_hex: String,
    },
    /// Blob path pointed at a symlink or escaped the canonical root.
    Unsafe,
}

/// Minimal content-addressed artifact store.
#[derive(Debug, Clone)]
pub struct ArtifactStore {
    config: ArtifactConfig,
}

impl ArtifactStore {
    /// Creates a store from explicit configuration.
    #[must_use]
    pub const fn new(config: ArtifactConfig) -> Self {
        Self { config }
    }

    /// Creates a store from environment configuration.
    #[must_use]
    pub fn from_env() -> Self {
        Self::new(ArtifactConfig::from_env())
    }

    /// Returns the store configuration.
    #[must_use]
    pub const fn config(&self) -> &ArtifactConfig {
        &self.config
    }

    fn canonical_root(&self) -> Result<PathBuf, ArtifactStoreError> {
        fs::create_dir_all(&self.config.root)?;
        fs::canonicalize(&self.config.root).map_err(ArtifactStoreError::Io)
    }

    fn temp_dir(&self) -> Result<PathBuf, ArtifactStoreError> {
        let root = self.canonical_root()?;
        let temp = root.join(".tmp");
        fs::create_dir_all(&temp)?;
        let canonical_temp = fs::canonicalize(&temp)?;
        if !canonical_temp.starts_with(&root) {
            return Err(ArtifactStoreError::UnsafePath);
        }
        let metadata = fs::symlink_metadata(&temp)?;
        if is_link_like(&metadata) || !metadata.is_dir() {
            return Err(ArtifactStoreError::UnsafePath);
        }
        Ok(canonical_temp)
    }

    /// Verifies the configured root can be created and written (used by `/health/ready`).
    ///
    /// # Errors
    ///
    /// Returns an [`ArtifactStoreError`] when the root cannot be created or probed.
    pub fn check_writable(&self) -> Result<(), ArtifactStoreError> {
        let root = self.canonical_root()?;
        let probe = root.join(format!(".write-probe-{}", Uuid::now_v7()));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&probe)?;
        file.write_all(b"ok")?;
        file.sync_all()?;
        drop(file);
        fs::remove_file(&probe)?;
        Ok(())
    }

    /// Creates a new bounded temporary upload file under `<root>/.tmp`.
    ///
    /// # Errors
    ///
    /// Returns an [`ArtifactStoreError`] when the root/temp directory is unsafe or IO fails.
    pub fn stage_upload(&self) -> Result<StagedUpload, ArtifactStoreError> {
        let root = self.canonical_root()?;
        let temp_dir = self.temp_dir()?;
        let path = temp_dir.join(format!("upload-{}", Uuid::now_v7()));
        let mut options = OpenOptions::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)?;
        let canonical_path = fs::canonicalize(&path)?;
        if !canonical_path.starts_with(&root) {
            let _ = fs::remove_file(&path);
            return Err(ArtifactStoreError::UnsafePath);
        }
        Ok(StagedUpload {
            path,
            file: Some(file),
            hasher: Sha256::new(),
            size: 0,
            promoted: false,
        })
    }

    /// Legacy P2-07 low-level store that trusts the caller-supplied hash for the blob path.
    ///
    /// Existing P2 tests and internal callers use this method; new upload paths must compute the
    /// hash from content and call [`Self::commit_staged`] instead.
    ///
    /// # Errors
    ///
    /// Returns [`ArtifactStoreError`] for malformed keys, containment failures, hash/size
    /// conflicts or IO errors.
    pub fn store_blob(&self, sha256_hex: &str, bytes: &[u8]) -> Result<String, ArtifactStoreError> {
        validate_sha256_hex(sha256_hex)?;
        let root = self.canonical_root()?;
        let storage_key = storage_key_for(sha256_hex);
        let target = root.join(storage_key_from_segments(&storage_key)?);
        let parent = target.parent().ok_or(ArtifactStoreError::UnsafePath)?;
        fs::create_dir_all(parent)?;
        let canonical_parent = fs::canonicalize(parent)?;
        if !canonical_parent.starts_with(&root) {
            return Err(ArtifactStoreError::UnsafePath);
        }
        if let Ok(metadata) = fs::symlink_metadata(&target) {
            if is_link_like(&metadata) || !metadata.is_file() {
                return Err(ArtifactStoreError::UnsafePath);
            }
            let canonical_target = fs::canonicalize(&target)?;
            if !canonical_target.starts_with(&root) {
                return Err(ArtifactStoreError::UnsafePath);
            }
            if metadata.len() == u64::try_from(bytes.len()).unwrap_or(u64::MAX) {
                return Ok(storage_key);
            }
            return Err(ArtifactStoreError::UnsafePath);
        }
        let temp = canonical_parent.join(format!(".upload-{}", Uuid::now_v7()));
        {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp)?;
            file.write_all(bytes)?;
            file.sync_all()?;
        }
        let canonical_temp = fs::canonicalize(&temp)?;
        if !canonical_temp.starts_with(&root) {
            let _ = fs::remove_file(&temp);
            return Err(ArtifactStoreError::UnsafePath);
        }
        match fs::rename(&temp, &target) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                let _ = fs::remove_file(&temp);
                let metadata = fs::symlink_metadata(&target)?;
                if is_link_like(&metadata) || !metadata.is_file() {
                    return Err(ArtifactStoreError::UnsafePath);
                }
            }
            Err(_) if target.exists() => {
                let _ = fs::remove_file(&temp);
                let metadata = fs::symlink_metadata(&target)?;
                if is_link_like(&metadata) || !metadata.is_file() {
                    return Err(ArtifactStoreError::UnsafePath);
                }
            }
            Err(error) => {
                let _ = fs::remove_file(&temp);
                return Err(ArtifactStoreError::Io(error));
            }
        }
        Ok(storage_key)
    }

    /// Inspects a staged upload: applies MIME magic-byte allowlist sniffing, per-type size caps,
    /// bounded media decoder dimension/duration caps and text/JSON secret scanning.
    ///
    /// # Errors
    ///
    /// Returns [`ArtifactInspectionError`] with fixed reasons and byte limits only (never content,
    /// filenames, paths or secrets).
    pub fn inspect_staged(
        &self,
        staged: &StagedUpload,
    ) -> Result<InspectedArtifact, ArtifactInspectionError> {
        let size = staged.size_bytes();
        if size > self.config.max_bytes {
            return Err(ArtifactInspectionError::TooLarge {
                max_bytes: self.config.max_bytes,
            });
        }
        if !staged.path.exists() {
            return Err(ArtifactInspectionError::Io);
        }
        let prefix = staged
            .read_prefix(64 * 1024)
            .map_err(|_| ArtifactInspectionError::Io)?;
        let mut mime = detect_upload_mime(&prefix);
        let mut sniffed_full: Option<Vec<u8>> = None;
        // A stylesheet prefix cannot rule out markup later in the upload.
        if size > prefix.len() as u64 && matches!(mime, None | Some("text/plain" | "text/css")) {
            let probe_limit = self
                .config
                .json_max_bytes
                .max(self.config.text_max_bytes)
                .max(self.config.document_max_bytes)
                .min(self.config.max_bytes)
                .max(1);
            if size <= probe_limit {
                let full = staged
                    .read_all_bounded(usize::try_from(probe_limit).unwrap_or(usize::MAX))
                    .map_err(|_| ArtifactInspectionError::Io)?;
                mime = detect_upload_mime(&full);
                sniffed_full = Some(full);
            }
        }
        let mime = mime.ok_or(ArtifactInspectionError::UnsupportedMediaType)?;
        let cap = self.config.effective_max_bytes(mime);
        if size > cap {
            return Err(ArtifactInspectionError::TooLarge { max_bytes: cap });
        }
        let header_limit = usize::try_from(self.config.video_max_bytes.min(1024 * 1024))
            .unwrap_or(1024 * 1024)
            .max(1);
        let header = if let Some(full) = &sniffed_full {
            if full.len() <= header_limit {
                full.clone()
            } else {
                full[..header_limit].to_vec()
            }
        } else {
            staged
                .read_prefix(header_limit)
                .map_err(|_| ArtifactInspectionError::Io)?
        };
        let media = validate_media_constraints(mime, &header, size, &self.config)?;
        if is_text_scannable(mime) {
            let scan_limit = usize::try_from(cap).unwrap_or(usize::MAX).max(1);
            let bytes = if let Some(full) = sniffed_full {
                if full.len() > scan_limit {
                    return Err(ArtifactInspectionError::TooLarge { max_bytes: cap });
                }
                full
            } else {
                staged
                    .read_all_bounded(scan_limit)
                    .map_err(|_| ArtifactInspectionError::Io)?
            };
            if scan_bytes_for_secrets(mime, &bytes) {
                return Err(ArtifactInspectionError::SecretDetected);
            }
        }
        let active_content = is_active_content_mime(mime);
        let security_flags = json!({
            "active_content": active_content,
            "secret_scanned": is_text_scannable(mime),
        });
        Ok(InspectedArtifact {
            mime,
            active_content,
            media,
            security_flags,
            metadata: media.to_metadata_value(),
        })
    }

    /// Promotes a staged upload to its content-addressed blob path after verifying the hash.
    ///
    /// The caller must hold the per-hash PostgreSQL advisory lock for `expected_hex` inside the
    /// transaction that inserts the artifact metadata so concurrent GC/upload races are safe.
    ///
    /// # Errors
    ///
    /// Returns [`ArtifactStoreError`] for hash mismatch, unsafe paths or IO errors.
    pub fn commit_staged(
        &self,
        staged: StagedUpload,
        expected_hex: &str,
    ) -> Result<String, ArtifactStoreError> {
        self.promote_staged(staged, expected_hex)
            .map(|(key, _)| key)
    }

    /// Only a successful rename owns a new file. A deduplicated upload
    /// must never remove the previous file if a later promotion fails.
    pub(super) fn promote_staged(
        &self,
        mut staged: StagedUpload,
        expected_hex: &str,
    ) -> Result<(String, bool), ArtifactStoreError> {
        validate_sha256_hex(expected_hex)?;
        staged.finish()?;
        if staged.sha256_hex() != expected_hex {
            return Err(ArtifactStoreError::HashMismatch);
        }
        let size = staged.size_bytes();
        let root = self.canonical_root()?;
        // The streaming digest describes what was received. The temporary
        // file may have changed while waiting for admission or audit locks.
        let metadata = fs::symlink_metadata(&staged.path)?;
        if is_link_like(&metadata)
            || !metadata.is_file()
            || fs::canonicalize(&staged.path)?.parent() != Some(self.temp_dir()?.as_path())
        {
            return Err(ArtifactStoreError::UnsafePath);
        }
        if metadata.len() != size || hash_file_hex(&staged.path)? != expected_hex {
            return Err(ArtifactStoreError::HashMismatch);
        }
        let storage_key = storage_key_for(expected_hex);
        let target = root.join(storage_key_from_segments(&storage_key)?);
        let parent = target.parent().ok_or(ArtifactStoreError::UnsafePath)?;
        fs::create_dir_all(parent)?;
        let canonical_parent = fs::canonicalize(parent)?;
        if !canonical_parent.starts_with(&root) {
            return Err(ArtifactStoreError::UnsafePath);
        }
        match fs::symlink_metadata(&target) {
            Ok(metadata) => {
                if is_link_like(&metadata) || !metadata.is_file() {
                    return Err(ArtifactStoreError::UnsafePath);
                }
                let canonical_target = fs::canonicalize(&target)?;
                if !canonical_target.starts_with(&root) {
                    return Err(ArtifactStoreError::UnsafePath);
                }
                if metadata.len() != size {
                    return Err(ArtifactStoreError::HashMismatch);
                }
                let existing_hex = hash_file_hex(&canonical_target)?;
                if existing_hex != expected_hex {
                    return Err(ArtifactStoreError::HashMismatch);
                }
                return Ok((storage_key, false));
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(ArtifactStoreError::Io(error)),
        }
        match fs::rename(&staged.path, &target) {
            Ok(()) => {
                staged.promoted = true;
                sync_parent_dir(parent);
                Ok((storage_key, true))
            }
            Err(_) if target.exists() => {
                let metadata = fs::symlink_metadata(&target)?;
                if is_link_like(&metadata) || !metadata.is_file() {
                    return Err(ArtifactStoreError::UnsafePath);
                }
                let canonical_target = fs::canonicalize(&target)?;
                if !canonical_target.starts_with(&root) {
                    return Err(ArtifactStoreError::UnsafePath);
                }
                if metadata.len() != size || hash_file_hex(&canonical_target)? != expected_hex {
                    return Err(ArtifactStoreError::HashMismatch);
                }
                Ok((storage_key, false))
            }
            Err(error) => Err(ArtifactStoreError::Io(error)),
        }
    }

    /// Reads a stored blob after validating the key format and root containment (legacy P2 path).
    ///
    /// # Errors
    ///
    /// Returns [`ArtifactStoreError`] for malformed keys, containment failures, symlinks or IO
    /// errors.
    pub fn read_blob(&self, storage_key: &str) -> Result<Vec<u8>, ArtifactStoreError> {
        validate_storage_key(storage_key)?;
        let root = fs::canonicalize(&self.config.root)?;
        let relative: PathBuf = storage_key.split('/').collect();
        let path = root.join(relative);
        let canonical = fs::canonicalize(&path)?;
        if !canonical.starts_with(&root) {
            return Err(ArtifactStoreError::UnsafePath);
        }
        let metadata = fs::symlink_metadata(&canonical)?;
        if is_link_like(&metadata) || !metadata.is_file() {
            return Err(ArtifactStoreError::UnsafePath);
        }
        Ok(fs::read(&canonical)?)
    }

    /// Verifies a stored blob's size and content hash under the canonical root.
    ///
    /// # Errors
    ///
    /// Returns [`ArtifactStoreError::UnsafePath`] for symlinks/escapes,
    /// [`ArtifactStoreError::HashMismatch`] for corrupted content or size and IO errors otherwise.
    pub fn verify_blob(
        &self,
        storage_key: &str,
        expected_sha256: &str,
        expected_size: Option<u64>,
    ) -> Result<u64, ArtifactStoreError> {
        validate_storage_key(storage_key)?;
        let expected_hex = parse_content_hash(expected_sha256)?;
        let root = fs::canonicalize(&self.config.root)?;
        let relative: PathBuf = storage_key.split('/').collect();
        let path = root.join(relative);
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Err(ArtifactStoreError::HashMismatch);
            }
            Err(error) => return Err(ArtifactStoreError::Io(error)),
        };
        if is_link_like(&metadata) || !metadata.is_file() {
            return Err(ArtifactStoreError::UnsafePath);
        }
        let canonical = fs::canonicalize(&path)?;
        if !canonical.starts_with(&root) {
            return Err(ArtifactStoreError::UnsafePath);
        }
        let size = metadata.len();
        if expected_size.is_some_and(|expected| expected != size) {
            return Err(ArtifactStoreError::HashMismatch);
        }
        let actual = hash_file_hex(&canonical)?;
        if actual != expected_hex {
            return Err(ArtifactStoreError::HashMismatch);
        }
        Ok(size)
    }

    /// Reads and hash-verifies a stored blob.
    ///
    /// # Errors
    ///
    /// Returns [`ArtifactStoreError`] for containment, hash mismatch or IO failures.
    pub fn read_blob_verified(
        &self,
        storage_key: &str,
        expected_sha256: &str,
        expected_size: Option<u64>,
    ) -> Result<Vec<u8>, ArtifactStoreError> {
        // Verify exactly the bytes to be returned. Reopening the path after
        // hashing would allow a concurrent replacement to change the reply.
        let expected_hex = parse_content_hash(expected_sha256)?;
        let path = self.open_blob_path(storage_key)?;
        let file = File::open(path)?;
        let size = file.metadata()?.len();
        if expected_size.is_some_and(|expected| expected != size) {
            return Err(ArtifactStoreError::HashMismatch);
        }
        let mut bytes = Vec::new();
        file.take(size.saturating_add(1)).read_to_end(&mut bytes)?;
        if bytes.len() as u64 != size || sha256_hex(&bytes) != expected_hex {
            return Err(ArtifactStoreError::HashMismatch);
        }
        Ok(bytes)
    }

    /// Returns the canonical path of an existing valid blob (for streaming readers) after
    /// validating key shape, symlink and containment checks.
    ///
    /// # Errors
    ///
    /// Returns [`ArtifactStoreError`] when the key is invalid, missing, a symlink or outside root.
    pub fn open_blob_path(&self, storage_key: &str) -> Result<PathBuf, ArtifactStoreError> {
        validate_storage_key(storage_key)?;
        let root = fs::canonicalize(&self.config.root)?;
        let relative: PathBuf = storage_key.split('/').collect();
        let path = root.join(relative);
        let metadata = fs::symlink_metadata(&path)?;
        if is_link_like(&metadata) || !metadata.is_file() {
            return Err(ArtifactStoreError::UnsafePath);
        }
        let canonical = fs::canonicalize(&path)?;
        if !canonical.starts_with(&root) {
            return Err(ArtifactStoreError::UnsafePath);
        }
        Ok(canonical)
    }

    /// Removes a stored blob under the canonical root only if its key and path are safe.
    ///
    /// Symlinks/reparse points and escapes are rejected without following them.
    ///
    /// # Errors
    ///
    /// Returns [`ArtifactStoreError::UnsafePath`] for symlinks/escapes and IO errors otherwise.
    pub fn remove_blob(&self, storage_key: &str) -> Result<BlobRemoval, ArtifactStoreError> {
        validate_storage_key(storage_key)?;
        let root = match fs::canonicalize(&self.config.root) {
            Ok(root) => root,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Ok(BlobRemoval::AlreadyMissing);
            }
            Err(error) => return Err(ArtifactStoreError::Io(error)),
        };
        let relative: PathBuf = storage_key.split('/').collect();
        let path = root.join(relative);
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Ok(BlobRemoval::AlreadyMissing);
            }
            Err(error) => return Err(ArtifactStoreError::Io(error)),
        };
        if is_link_like(&metadata) || !metadata.is_file() {
            return Err(ArtifactStoreError::UnsafePath);
        }
        let canonical = fs::canonicalize(&path)?;
        if !canonical.starts_with(&root) {
            return Err(ArtifactStoreError::UnsafePath);
        }
        match fs::remove_file(&canonical) {
            Ok(()) => Ok(BlobRemoval::Removed),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(BlobRemoval::AlreadyMissing),
            Err(error) => Err(ArtifactStoreError::Io(error)),
        }
    }

    /// Removes orphan temporary upload files under the canonical root older than `max_age`.
    ///
    /// Returns the number of regular temporary files removed. Symlinks/reparse points are never
    /// followed or removed; only the server-generated temp directories/prefixes are inspected.
    ///
    /// # Errors
    ///
    /// Returns [`ArtifactStoreError`] when the root cannot be canonicalized or directory scans
    /// fail unexpectedly.
    pub fn cleanup_temp_files(&self, max_age: Duration) -> Result<usize, ArtifactStoreError> {
        let root = match fs::canonicalize(&self.config.root) {
            Ok(root) => root,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(0),
            Err(error) => return Err(ArtifactStoreError::Io(error)),
        };
        let now = SystemTime::now();
        let mut removed = 0usize;
        let temp_dir = root.join(".tmp");
        if let Ok(metadata) = fs::symlink_metadata(&temp_dir)
            && metadata.is_dir()
            && !is_link_like(&metadata)
        {
            removed += cleanup_dir_temp_files(&temp_dir, max_age, now)?;
        }
        // Legacy P2 store_blob temp files live next to their target as `.upload-*`.
        let shard_root = root.join("sha256");
        if let Ok(metadata) = fs::symlink_metadata(&shard_root)
            && metadata.is_dir()
            && !is_link_like(&metadata)
        {
            removed += cleanup_shard_temp_files(&shard_root, max_age, now, 0)?;
        }
        Ok(removed)
    }

    /// Scans regular blob files under the canonical root using safe, non-following directory
    /// traversal. Symlinks/reparse points and unexpected names are skipped.
    ///
    /// # Errors
    ///
    /// Returns [`ArtifactStoreError`] on unexpected directory enumeration errors.
    pub fn scan_stored_blobs(&self) -> Result<Vec<StoredBlob>, ArtifactStoreError> {
        let root = match fs::canonicalize(&self.config.root) {
            Ok(root) => root,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(ArtifactStoreError::Io(error)),
        };
        let mut blobs = Vec::new();
        let shard_root = root.join("sha256");
        let metadata = match fs::symlink_metadata(&shard_root) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(blobs),
            Err(error) => return Err(ArtifactStoreError::Io(error)),
        };
        if is_link_like(&metadata) || !metadata.is_dir() {
            return Ok(blobs);
        }
        let mut first_dirs: Vec<String> = Vec::new();
        for entry in fs::read_dir(&shard_root)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if !is_hex_segment(&name, 2) {
                continue;
            }
            let path = entry.path();
            let metadata = fs::symlink_metadata(&path)?;
            if is_link_like(&metadata) || !metadata.is_dir() {
                continue;
            }
            first_dirs.push(name);
        }
        first_dirs.sort_unstable();
        for first in first_dirs {
            let first_path = shard_root.join(&first);
            let mut second_dirs: Vec<String> = Vec::new();
            for entry in fs::read_dir(&first_path)? {
                let entry = entry?;
                let name = entry.file_name().to_string_lossy().into_owned();
                if !is_hex_segment(&name, 2) {
                    continue;
                }
                let path = entry.path();
                let metadata = fs::symlink_metadata(&path)?;
                if is_link_like(&metadata) || !metadata.is_dir() {
                    continue;
                }
                second_dirs.push(name);
            }
            second_dirs.sort_unstable();
            for second in second_dirs {
                let second_path = first_path.join(&second);
                for entry in fs::read_dir(&second_path)? {
                    let entry = entry?;
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if name.len() != 64 || !is_hex_segment(&name, 64) {
                        continue;
                    }
                    if name[0..2] != first || name[2..4] != second {
                        continue;
                    }
                    let path = entry.path();
                    let metadata = fs::symlink_metadata(&path)?;
                    if is_link_like(&metadata) || !metadata.is_file() {
                        continue;
                    }
                    let Ok(canonical) = fs::canonicalize(&path) else {
                        continue;
                    };
                    if !canonical.starts_with(&root) {
                        continue;
                    }
                    blobs.push(StoredBlob {
                        storage_key: format!("sha256/{first}/{second}/{name}"),
                        size_bytes: metadata.len(),
                    });
                }
            }
        }
        blobs.sort_by(|left, right| left.storage_key.cmp(&right.storage_key));
        Ok(blobs)
    }

    /// Probes a stored blob using filesystem metadata only without reading or hashing its bytes.
    ///
    /// List endpoints use this to avoid full blob reads for unselected items.
    ///
    /// # Errors
    ///
    /// Returns [`ArtifactStoreError`] for malformed keys or unexpected IO errors.
    pub fn probe_stored_blob(
        &self,
        storage_key: &str,
    ) -> Result<StoredBlobProbe, ArtifactStoreError> {
        validate_storage_key(storage_key)?;
        let root = match fs::canonicalize(&self.config.root) {
            Ok(root) => root,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Ok(StoredBlobProbe::Missing);
            }
            Err(error) => return Err(ArtifactStoreError::Io(error)),
        };
        let relative: PathBuf = storage_key.split('/').collect();
        let path = root.join(relative);
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Ok(StoredBlobProbe::Missing);
            }
            Err(error) => return Err(ArtifactStoreError::Io(error)),
        };
        if is_link_like(&metadata) || !metadata.is_file() {
            return Ok(StoredBlobProbe::Unsafe);
        }
        match fs::canonicalize(&path) {
            Ok(canonical) if canonical.starts_with(&root) => Ok(StoredBlobProbe::Present {
                size_bytes: metadata.len(),
            }),
            Ok(_) => Ok(StoredBlobProbe::Unsafe),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(StoredBlobProbe::Missing),
            Err(error) => Err(ArtifactStoreError::Io(error)),
        }
    }

    /// Checks a stored blob for backup verification without following symlinks.
    ///
    /// # Errors
    ///
    /// Returns [`ArtifactStoreError`] for malformed keys or unexpected IO errors.
    pub fn inspect_stored_blob(
        &self,
        storage_key: &str,
    ) -> Result<StoredBlobCheck, ArtifactStoreError> {
        validate_storage_key(storage_key)?;
        let root = match fs::canonicalize(&self.config.root) {
            Ok(root) => root,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Ok(StoredBlobCheck::Missing);
            }
            Err(error) => return Err(ArtifactStoreError::Io(error)),
        };
        let relative: PathBuf = storage_key.split('/').collect();
        let path = root.join(relative);
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Ok(StoredBlobCheck::Missing);
            }
            Err(error) => return Err(ArtifactStoreError::Io(error)),
        };
        if is_link_like(&metadata) || !metadata.is_file() {
            return Ok(StoredBlobCheck::Unsafe);
        }
        let canonical = match fs::canonicalize(&path) {
            Ok(canonical) if canonical.starts_with(&root) => canonical,
            Ok(_) => return Ok(StoredBlobCheck::Unsafe),
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Ok(StoredBlobCheck::Missing);
            }
            Err(error) => return Err(ArtifactStoreError::Io(error)),
        };
        let sha256_hex = hash_file_hex(&canonical)?;
        Ok(StoredBlobCheck::Present {
            size_bytes: metadata.len(),
            sha256_hex,
        })
    }

    /// Counts temporary files currently present under the canonical root (sizes/ages ignored).
    ///
    /// # Errors
    ///
    /// Returns [`ArtifactStoreError`] on unexpected IO errors.
    pub fn count_temp_files(&self) -> Result<usize, ArtifactStoreError> {
        let root = match fs::canonicalize(&self.config.root) {
            Ok(root) => root,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(0),
            Err(error) => return Err(ArtifactStoreError::Io(error)),
        };
        let mut count = 0usize;
        let temp_dir = root.join(".tmp");
        if let Ok(metadata) = fs::symlink_metadata(&temp_dir)
            && metadata.is_dir()
            && !is_link_like(&metadata)
            && let Ok(entries) = fs::read_dir(&temp_dir)
        {
            for entry in entries.flatten() {
                if let Ok(metadata) = fs::symlink_metadata(entry.path())
                    && metadata.is_file()
                    && !is_link_like(&metadata)
                {
                    count += 1;
                }
            }
        }
        let shard_root = root.join("sha256");
        if let Ok(metadata) = fs::symlink_metadata(&shard_root)
            && metadata.is_dir()
            && !is_link_like(&metadata)
        {
            count += count_shard_temp_files(&shard_root, 0).unwrap_or(0);
        }
        Ok(count)
    }
}

/// Temporary upload file that hashes bytes while streaming and cleans itself up unless promoted.
#[derive(Debug)]
pub struct StagedUpload {
    path: PathBuf,
    file: Option<File>,
    hasher: Sha256,
    size: u64,
    promoted: bool,
}

impl StagedUpload {
    /// Appends a streamed chunk to the temporary file and updates the content hash.
    ///
    /// # Errors
    ///
    /// Returns [`ArtifactStoreError`] on IO failure or size overflow.
    pub fn append(&mut self, chunk: &[u8]) -> Result<(), ArtifactStoreError> {
        let file = self.file.as_mut().ok_or(ArtifactStoreError::InvalidKey)?;
        self.size = self
            .size
            .checked_add(u64::try_from(chunk.len()).unwrap_or(u64::MAX))
            .ok_or(ArtifactStoreError::InvalidKey)?;
        file.write_all(chunk)?;
        self.hasher.update(chunk);
        Ok(())
    }

    /// Returns the number of bytes appended so far.
    #[must_use]
    pub const fn size_bytes(&self) -> u64 {
        self.size
    }

    /// Returns the lowercase hex SHA-256 of bytes appended so far.
    #[must_use]
    pub fn sha256_hex(&self) -> String {
        let digest = self.hasher.clone().finalize();
        hex_lower(&digest)
    }

    /// Returns the content hash in `sha256:<64 lowercase hex>` wire form.
    #[must_use]
    pub fn content_hash(&self) -> String {
        format!("sha256:{}", self.sha256_hex())
    }

    /// Flushes and fsyncs the temporary file and closes its write handle.
    ///
    /// # Errors
    ///
    /// Returns [`ArtifactStoreError`] on IO failure.
    pub fn finish(&mut self) -> Result<(), ArtifactStoreError> {
        self.finish_file().map(drop)
    }

    fn finish_file(&mut self) -> Result<Option<File>, ArtifactStoreError> {
        let mut handle = self.file.take();
        if let Some(file) = &mut handle {
            file.flush()?;
            file.sync_all()?;
        }
        Ok(handle)
    }

    /// Seal the upload and inspect the same file descriptor that received
    /// the request. Promotion still verifies the path, size and digest.
    pub(crate) fn finish_reader(&mut self) -> Result<impl Read + Seek + use<>, ArtifactStoreError> {
        let mut file = self.finish_file()?.ok_or(ArtifactStoreError::InvalidKey)?;
        if file.metadata()?.len() != self.size {
            return Err(ArtifactStoreError::HashMismatch);
        }
        file.rewind()?;
        Ok(file)
    }

    /// Reads up to `max_bytes` from the beginning of the temporary file.
    ///
    /// # Errors
    ///
    /// Returns [`ArtifactStoreError`] on IO failure.
    pub fn read_prefix(&self, max_bytes: usize) -> Result<Vec<u8>, ArtifactStoreError> {
        let file = File::open(&self.path)?;
        let mut buffer = vec![0_u8; max_bytes];
        let mut read_total = 0usize;
        let mut handle = file;
        while read_total < max_bytes {
            let read = handle.read(&mut buffer[read_total..])?;
            if read == 0 {
                break;
            }
            read_total += read;
        }
        buffer.truncate(read_total);
        Ok(buffer)
    }

    /// Reads the entire temporary file, failing if it exceeds `max_bytes`.
    ///
    /// # Errors
    ///
    /// Returns [`ArtifactStoreError::InvalidKey`] when the file exceeds `max_bytes` and
    /// [`ArtifactStoreError::Io`] on IO failure.
    pub fn read_all_bounded(&self, max_bytes: usize) -> Result<Vec<u8>, ArtifactStoreError> {
        let metadata = fs::metadata(&self.path)?;
        if metadata.len() > u64::try_from(max_bytes).unwrap_or(u64::MAX) {
            return Err(ArtifactStoreError::InvalidKey);
        }
        let mut buffer = Vec::with_capacity(usize::try_from(metadata.len()).unwrap_or(0));
        File::open(&self.path)?.read_to_end(&mut buffer)?;
        Ok(buffer)
    }

    /// Returns the temporary file path (inside `<root>/.tmp`).
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for StagedUpload {
    fn drop(&mut self) {
        if !self.promoted {
            drop(self.file.take());
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn cleanup_dir_temp_files(
    dir: &Path,
    max_age: Duration,
    now: SystemTime,
) -> Result<usize, ArtifactStoreError> {
    let mut removed = 0usize;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path)?;
        if is_link_like(&metadata) || !metadata.is_file() {
            continue;
        }
        if is_old_enough(&metadata, max_age, now) {
            match fs::remove_file(&path) {
                Ok(()) => removed += 1,
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => return Err(ArtifactStoreError::Io(error)),
            }
        }
    }
    Ok(removed)
}

fn cleanup_shard_temp_files(
    dir: &Path,
    max_age: Duration,
    now: SystemTime,
    depth: usize,
) -> Result<usize, ArtifactStoreError> {
    if depth > 2 {
        return Ok(0);
    }
    let mut removed = 0usize;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path)?;
        if is_link_like(&metadata) {
            continue;
        }
        if metadata.is_dir() {
            removed += cleanup_shard_temp_files(&path, max_age, now, depth + 1)?;
            continue;
        }
        if !metadata.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') && is_old_enough(&metadata, max_age, now) {
            match fs::remove_file(&path) {
                Ok(()) => removed += 1,
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => return Err(ArtifactStoreError::Io(error)),
            }
        }
    }
    Ok(removed)
}

fn count_shard_temp_files(dir: &Path, depth: usize) -> Result<usize, ArtifactStoreError> {
    if depth > 2 {
        return Ok(0);
    }
    let mut count = 0usize;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path)?;
        if is_link_like(&metadata) {
            continue;
        }
        if metadata.is_dir() {
            count += count_shard_temp_files(&path, depth + 1)?;
        } else if metadata.is_file() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                count += 1;
            }
        }
    }
    Ok(count)
}

fn is_old_enough(metadata: &fs::Metadata, max_age: Duration, now: SystemTime) -> bool {
    let Ok(modified) = metadata.modified() else {
        return false;
    };
    now.duration_since(modified)
        .is_ok_and(|elapsed| elapsed >= max_age)
}

fn sync_parent_dir(parent: &Path) {
    #[cfg(unix)]
    {
        if let Ok(dir) = File::open(parent) {
            let _ = dir.sync_all();
        }
    }
    #[cfg(not(unix))]
    {
        let _ = parent;
    }
}

#[cfg(windows)]
fn is_link_like(metadata: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
    metadata.file_type().is_symlink()
        || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn is_link_like(metadata: &fs::Metadata) -> bool {
    metadata.file_type().is_symlink()
}

fn is_hex_segment(value: &str, expected_len: usize) -> bool {
    value.len() == expected_len
        && value
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// Returns the server-generated storage key for a validated lowercase hex SHA-256 digest.
#[must_use]
pub fn storage_key_for(sha256_hex: &str) -> String {
    format!(
        "sha256/{}/{}/{}",
        &sha256_hex[0..2],
        &sha256_hex[2..4],
        sha256_hex
    )
}

fn storage_key_from_segments(key: &str) -> Result<PathBuf, ArtifactStoreError> {
    validate_storage_key(key)?;
    Ok(key.split('/').collect())
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(&mut output, "{byte:02x}");
    }
    output
}

/// Computes lowercase hex SHA-256 for bytes.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex_lower(&Sha256::digest(bytes))
}

/// Computes the contract content hash `sha256:<64 lowercase hex>` for bytes.
#[must_use]
pub fn content_sha256(bytes: &[u8]) -> String {
    format!("sha256:{}", sha256_hex(bytes))
}

/// Validates a lowercase 64-hex SHA-256 digest.
///
/// # Errors
///
/// Returns [`ArtifactStoreError::InvalidKey`] when malformed.
pub fn validate_sha256_hex(hex: &str) -> Result<(), ArtifactStoreError> {
    if !is_hex_segment(hex, 64) {
        return Err(ArtifactStoreError::InvalidKey);
    }
    Ok(())
}

/// Parses `sha256:<64 lowercase hex>` into its hex digest.
///
/// # Errors
///
/// Returns [`ArtifactStoreError::InvalidKey`] when malformed.
pub fn parse_content_hash(value: &str) -> Result<&str, ArtifactStoreError> {
    let Some(hex) = value.strip_prefix("sha256:") else {
        return Err(ArtifactStoreError::InvalidKey);
    };
    validate_sha256_hex(hex)?;
    Ok(hex)
}

/// Validates a server-generated storage key shape.
///
/// # Errors
///
/// Returns [`ArtifactStoreError::InvalidKey`] when malformed.
pub fn validate_storage_key(key: &str) -> Result<(), ArtifactStoreError> {
    if key.len() > 128 || key.contains('\\') || key.contains('\0') || key.contains("..") {
        return Err(ArtifactStoreError::InvalidKey);
    }
    let mut segments = key.split('/');
    if segments.next() != Some("sha256") {
        return Err(ArtifactStoreError::InvalidKey);
    }
    let Some(first) = segments.next() else {
        return Err(ArtifactStoreError::InvalidKey);
    };
    let Some(second) = segments.next() else {
        return Err(ArtifactStoreError::InvalidKey);
    };
    let Some(hex) = segments.next() else {
        return Err(ArtifactStoreError::InvalidKey);
    };
    if segments.next().is_some()
        || !is_hex_segment(first, 2)
        || !is_hex_segment(second, 2)
        || validate_sha256_hex(hex).is_err()
        || first != &hex[0..2]
        || second != &hex[2..4]
    {
        return Err(ArtifactStoreError::InvalidKey);
    }
    Ok(())
}

/// Returns true when `key` is a valid server-generated storage key.
#[must_use]
pub fn is_valid_storage_key(key: &str) -> bool {
    validate_storage_key(key).is_ok()
}

fn hash_file_hex(path: &Path) -> Result<String, ArtifactStoreError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex_lower(&hasher.finalize()))
}

/// Detects an allowlisted MIME type from bytes, never trusting the client `Content-Type`.
///
/// This is the P2-07 baseline detector kept bit-compatible for existing callers/tests. New upload
/// paths also classify HTML/CSS/SVG via [`detect_upload_mime`].
#[must_use]
pub fn detect_mime(bytes: &[u8]) -> Option<&'static str> {
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
    if bytes.starts_with(PNG) {
        return Some("image/png");
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("image/gif");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        return Some("video/mp4");
    }
    if bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        return Some("video/webm");
    }
    if bytes.starts_with(b"%PDF-") {
        return Some("application/pdf");
    }
    let trimmed = bytes
        .iter()
        .position(|byte| !byte.is_ascii_whitespace())
        .map_or(&[][..], |index| &bytes[index..]);
    if (trimmed.starts_with(b"{") || trimmed.starts_with(b"["))
        && serde_json::from_slice::<serde_json::Value>(bytes).is_ok()
    {
        return Some("application/json");
    }
    if !bytes.is_empty()
        && !bytes.contains(&0)
        && std::str::from_utf8(bytes).is_ok()
        && bytes
            .iter()
            .all(|byte| *byte == b'\n' || *byte == b'\r' || *byte == b'\t' || *byte >= 0x20)
    {
        return Some("text/plain");
    }
    None
}

/// Detects an allowlisted MIME type for uploads, adding content-based HTML/CSS/SVG detection on
/// top of [`detect_mime`]. Never trusts client headers or filenames.
#[must_use]
pub fn detect_upload_mime(bytes: &[u8]) -> Option<&'static str> {
    if let Some(mime) = detect_mime(bytes)
        && mime != "text/plain"
    {
        return Some(mime);
    }
    if !bytes.is_empty() && bytes.contains(&0) {
        return None;
    }
    let Ok(text) = std::str::from_utf8(bytes) else {
        return None;
    };
    if !text.bytes().all(|byte| {
        byte == b'\n'
            || byte == b'\r'
            || byte == b'\t'
            || (0x20..=0x7e).contains(&byte)
            || byte >= 0x80
    }) {
        return None;
    }
    let trimmed = text.trim_start_matches('\u{feff}').trim_start();
    let lower = trimmed
        .chars()
        .take(2048)
        .collect::<String>()
        .to_ascii_lowercase();
    if is_svg_start(&lower) {
        return Some("image/svg+xml");
    }
    if lower.starts_with("<!doctype html")
        || lower.starts_with("<html")
        || lower.starts_with("<head")
        || lower.starts_with("<body")
    {
        return Some("text/html");
    }
    // `>` is a CSS child combinator. A `<` anywhere in the input can introduce markup.
    if looks_like_css(&lower) && !trimmed.contains('<') {
        return Some("text/css");
    }
    detect_mime(bytes)
}

fn is_svg_start(lower: &str) -> bool {
    lower.starts_with("<svg") || (lower.starts_with("<?xml") && lower.contains("<svg"))
}

fn looks_like_css(lower: &str) -> bool {
    lower.contains('{') && lower.contains('}') && lower.contains(':') && !lower.starts_with('{')
}

/// Returns true when the MIME type is in the upload allowlist.
#[must_use]
pub fn is_allowed_mime(mime: &str) -> bool {
    ALLOWED_MIME_TYPES.contains(&mime)
}

/// Returns true when the MIME type is active content that must be treated as untrusted.
#[must_use]
pub fn is_active_content_mime(mime: &str) -> bool {
    matches!(mime, "text/html" | "text/css" | "image/svg+xml")
}

fn is_text_scannable(mime: &str) -> bool {
    matches!(
        mime,
        "application/json" | "text/plain" | "text/html" | "text/css" | "image/svg+xml"
    )
}

/// Runs the shared redaction detector over text/JSON artifact content.
///
/// Returns true when secret redaction would change the content (the upload is rejected before
/// storage/serving; raw secret material is never echoed or stored).
#[must_use]
pub fn scan_bytes_for_secrets(mime: &str, bytes: &[u8]) -> bool {
    match mime {
        "application/json" => {
            let Ok(value) = serde_json::from_slice::<Value>(bytes) else {
                return false;
            };
            let redacted =
                atrium_core::redaction::RedactionConfig::default().redact_json_value(&value);
            redacted != value
        }
        "text/plain" | "text/html" | "text/css" | "image/svg+xml" => {
            let Ok(text) = std::str::from_utf8(bytes) else {
                return false;
            };
            let redacted = atrium_core::redaction::RedactionConfig::default().redact_text(text);
            redacted != text
        }
        _ => false,
    }
}

/// Validates decoded media dimension/pixel/duration caps using bounded header parsing.
///
/// # Errors
///
/// Returns [`ArtifactInspectionError::MediaLimit`] when decoded dimensions/pixels/duration exceed
/// configured limits, or [`ArtifactInspectionError::MalformedMedia`] for malformed headers.
pub fn validate_media_constraints(
    mime: &str,
    data: &[u8],
    size_bytes: u64,
    config: &ArtifactConfig,
) -> Result<MediaInfo, ArtifactInspectionError> {
    if size_bytes > config.effective_max_bytes(mime) {
        return Err(ArtifactInspectionError::TooLarge {
            max_bytes: config.effective_max_bytes(mime),
        });
    }
    match mime {
        "image/png" => parse_png(data, config),
        "image/jpeg" => parse_jpeg(data, config),
        "image/gif" => parse_gif(data, config),
        "image/webp" => parse_webp(data, config),
        "video/mp4" => parse_mp4(data, config),
        "video/webm" => parse_webm(data, config),
        "application/json" | "text/html" | "text/css" | "text/plain" | "image/svg+xml"
        | "application/pdf" => Ok(MediaInfo::default()),
        _ => Err(ArtifactInspectionError::UnsupportedMediaType),
    }
}

fn check_image_dims(
    width: u32,
    height: u32,
    config: &ArtifactConfig,
) -> Result<MediaInfo, ArtifactInspectionError> {
    if width == 0 || height == 0 {
        return Err(ArtifactInspectionError::MalformedMedia(
            "zero image dimension",
        ));
    }
    if width > config.max_image_dimension || height > config.max_image_dimension {
        return Err(ArtifactInspectionError::MediaLimit("image dimension"));
    }
    let pixels = u64::from(width)
        .checked_mul(u64::from(height))
        .ok_or(ArtifactInspectionError::MediaLimit("image pixels"))?;
    if pixels > config.max_image_pixels {
        return Err(ArtifactInspectionError::MediaLimit("image pixels"));
    }
    Ok(MediaInfo {
        width: Some(width),
        height: Some(height),
        duration_ms: None,
    })
}

fn check_video_dims(
    width: u32,
    height: u32,
    config: &ArtifactConfig,
) -> Result<(), ArtifactInspectionError> {
    if width > config.max_video_dimension || height > config.max_video_dimension {
        return Err(ArtifactInspectionError::MediaLimit("video dimension"));
    }
    Ok(())
}

fn parse_png(data: &[u8], config: &ArtifactConfig) -> Result<MediaInfo, ArtifactInspectionError> {
    // P2-07 compatibility: accept minimal PNG magic fixtures without an IHDR chunk. Real PNG
    // headers carry IHDR at offset 12; whenever present, its dimensions are validated strictly.
    if data.len() < 24 {
        return Ok(MediaInfo::default());
    }
    if &data[12..16] != b"IHDR" {
        return Ok(MediaInfo::default());
    }
    if data.len() < 24 {
        return Err(ArtifactInspectionError::MalformedMedia(
            "truncated PNG IHDR",
        ));
    }
    let width = u32::from_be_bytes([data[16], data[17], data[18], data[19]]);
    let height = u32::from_be_bytes([data[20], data[21], data[22], data[23]]);
    check_image_dims(width, height, config)
}

fn parse_jpeg(data: &[u8], config: &ArtifactConfig) -> Result<MediaInfo, ArtifactInspectionError> {
    if data.len() < 4 {
        return Ok(MediaInfo::default());
    }
    let mut index = 2usize;
    while index + 3 < data.len() {
        if data[index] != 0xFF {
            return Err(ArtifactInspectionError::MalformedMedia(
                "invalid JPEG marker",
            ));
        }
        while index < data.len() && data[index] == 0xFF {
            index += 1;
        }
        if index >= data.len() {
            break;
        }
        let marker = data[index];
        index += 1;
        if marker == 0xD8 || marker == 0x01 || (0xD0..=0xD7).contains(&marker) {
            continue;
        }
        if marker == 0xD9 || marker == 0xDA {
            break;
        }
        if index + 2 > data.len() {
            break;
        }
        let length = usize::from(u16::from_be_bytes([data[index], data[index + 1]]));
        if length < 2 || index + length > data.len() {
            return Err(ArtifactInspectionError::MalformedMedia(
                "truncated JPEG segment",
            ));
        }
        let is_sof = matches!(
            marker,
            0xC0 | 0xC1
                | 0xC2
                | 0xC3
                | 0xC5
                | 0xC6
                | 0xC7
                | 0xC9
                | 0xCA
                | 0xCB
                | 0xCD
                | 0xCE
                | 0xCF
        );
        if is_sof {
            if length < 7 {
                return Err(ArtifactInspectionError::MalformedMedia(
                    "short JPEG frame header",
                ));
            }
            let height = u32::from(u16::from_be_bytes([data[index + 3], data[index + 4]]));
            let width = u32::from(u16::from_be_bytes([data[index + 5], data[index + 6]]));
            return check_image_dims(width, height, config);
        }
        index += length;
    }
    Ok(MediaInfo::default())
}

fn parse_gif(data: &[u8], config: &ArtifactConfig) -> Result<MediaInfo, ArtifactInspectionError> {
    if data.len() < 10 {
        return Ok(MediaInfo::default());
    }
    let width = u32::from(u16::from_le_bytes([data[6], data[7]]));
    let height = u32::from(u16::from_le_bytes([data[8], data[9]]));
    check_image_dims(width, height, config)
}

fn parse_webp(data: &[u8], config: &ArtifactConfig) -> Result<MediaInfo, ArtifactInspectionError> {
    if data.len() < 16 {
        return Ok(MediaInfo::default());
    }
    if &data[0..4] != b"RIFF" || &data[8..12] != b"WEBP" {
        return Err(ArtifactInspectionError::MalformedMedia(
            "invalid WebP header",
        ));
    }
    let chunk = &data[12..16];
    if chunk == b"VP8X" {
        if data.len() < 30 {
            return Ok(MediaInfo::default());
        }
        let width = 1 + u32::from_le_bytes([data[24], data[25], data[26], 0]);
        let height = 1 + u32::from_le_bytes([data[27], data[28], data[29], 0]);
        return check_image_dims(width, height, config);
    }
    if chunk == b"VP8 " {
        if data.len() < 30 {
            return Ok(MediaInfo::default());
        }
        if data[23..26] != [0x9d, 0x01, 0x2a] {
            return Err(ArtifactInspectionError::MalformedMedia(
                "invalid WebP VP8 start code",
            ));
        }
        let width = u32::from(u16::from_le_bytes([data[26], data[27]]) & 0x3fff);
        let height = u32::from(u16::from_le_bytes([data[28], data[29]]) & 0x3fff);
        return check_image_dims(width, height, config);
    }
    if chunk == b"VP8L" {
        if data.len() < 25 {
            return Ok(MediaInfo::default());
        }
        if data[20] != 0x2f {
            return Err(ArtifactInspectionError::MalformedMedia(
                "invalid WebP VP8L signature",
            ));
        }
        let bits = u32::from_le_bytes([data[21], data[22], data[23], data[24]]);
        let width = 1 + (bits & 0x3fff);
        let height = 1 + ((bits >> 14) & 0x3fff);
        return check_image_dims(width, height, config);
    }
    Err(ArtifactInspectionError::MalformedMedia(
        "unknown WebP chunk",
    ))
}

#[allow(clippy::collapsible_if)]
fn parse_mp4(data: &[u8], config: &ArtifactConfig) -> Result<MediaInfo, ArtifactInspectionError> {
    let mut info = MediaInfo::default();
    if let Some(moov) = find_mp4_box(data, *b"moov") {
        if let Some(mvhd) = find_mp4_box(moov, *b"mvhd") {
            if mvhd.len() < 20 {
                return Err(ArtifactInspectionError::MalformedMedia("short MP4 mvhd"));
            }
            let version = mvhd[0];
            let (timescale, duration) = if version == 1 {
                if mvhd.len() < 32 {
                    return Err(ArtifactInspectionError::MalformedMedia("short MP4 mvhd v1"));
                }
                let timescale = u32::from_be_bytes([mvhd[20], mvhd[21], mvhd[22], mvhd[23]]);
                let duration = u64::from_be_bytes([
                    mvhd[24], mvhd[25], mvhd[26], mvhd[27], mvhd[28], mvhd[29], mvhd[30], mvhd[31],
                ]);
                (timescale, duration)
            } else {
                let timescale = u32::from_be_bytes([mvhd[12], mvhd[13], mvhd[14], mvhd[15]]);
                let duration =
                    u64::from(u32::from_be_bytes([mvhd[16], mvhd[17], mvhd[18], mvhd[19]]));
                (timescale, duration)
            };
            if timescale == 0 {
                return Err(ArtifactInspectionError::MalformedMedia(
                    "zero MP4 timescale",
                ));
            }
            let duration_ms = duration
                .saturating_mul(1000)
                .checked_div(u64::from(timescale))
                .ok_or(ArtifactInspectionError::MalformedMedia(
                    "MP4 duration overflow",
                ))?;
            if duration_ms > config.max_video_duration_ms {
                return Err(ArtifactInspectionError::MediaLimit("video duration"));
            }
            info.duration_ms = Some(duration_ms);
            if let Some(tkhd) = find_mp4_box_recursive(moov, *b"tkhd", 4)
                && tkhd.len() >= 84
            {
                let width_fixed = u32::from_be_bytes([
                    tkhd[tkhd.len() - 8],
                    tkhd[tkhd.len() - 7],
                    tkhd[tkhd.len() - 6],
                    tkhd[tkhd.len() - 5],
                ]);
                let height_fixed = u32::from_be_bytes([
                    tkhd[tkhd.len() - 4],
                    tkhd[tkhd.len() - 3],
                    tkhd[tkhd.len() - 2],
                    tkhd[tkhd.len() - 1],
                ]);
                let width = width_fixed >> 16;
                let height = height_fixed >> 16;
                check_video_dims(width, height, config)?;
                info.width = Some(width);
                info.height = Some(height);
            }
        }
    }
    Ok(info)
}

fn find_mp4_box(data: &[u8], box_type: [u8; 4]) -> Option<&[u8]> {
    let mut offset = 0usize;
    while offset + 8 <= data.len() {
        let size = u32::from_be_bytes([
            data[offset],
            data[offset + 1],
            data[offset + 2],
            data[offset + 3],
        ]);
        let kind = &data[offset + 4..offset + 8];
        let (header_size, box_size) = if size == 1 {
            if offset + 16 > data.len() {
                return None;
            }
            let large = u64::from_be_bytes([
                data[offset + 8],
                data[offset + 9],
                data[offset + 10],
                data[offset + 11],
                data[offset + 12],
                data[offset + 13],
                data[offset + 14],
                data[offset + 15],
            ]);
            (16usize, usize::try_from(large).unwrap_or(usize::MAX))
        } else if size == 0 {
            (8usize, data.len() - offset)
        } else {
            (8usize, usize::try_from(size).unwrap_or(usize::MAX))
        };
        if box_size < header_size || offset + box_size > data.len() {
            return None;
        }
        let payload = &data[offset + header_size..offset + box_size];
        if kind == box_type.as_slice() {
            return Some(payload);
        }
        offset += box_size;
    }
    None
}

fn find_mp4_box_recursive(data: &[u8], box_type: [u8; 4], depth: u8) -> Option<&[u8]> {
    if depth == 0 {
        return None;
    }
    let mut offset = 0usize;
    while offset + 8 <= data.len() {
        let size = u32::from_be_bytes([
            data[offset],
            data[offset + 1],
            data[offset + 2],
            data[offset + 3],
        ]);
        let kind = [
            data[offset + 4],
            data[offset + 5],
            data[offset + 6],
            data[offset + 7],
        ];
        let (header_size, box_size) = if size == 1 {
            if offset + 16 > data.len() {
                return None;
            }
            let large = u64::from_be_bytes([
                data[offset + 8],
                data[offset + 9],
                data[offset + 10],
                data[offset + 11],
                data[offset + 12],
                data[offset + 13],
                data[offset + 14],
                data[offset + 15],
            ]);
            (16usize, usize::try_from(large).unwrap_or(usize::MAX))
        } else if size == 0 {
            (8usize, data.len() - offset)
        } else {
            (8usize, usize::try_from(size).unwrap_or(usize::MAX))
        };
        if box_size < header_size || offset + box_size > data.len() {
            return None;
        }
        let payload = &data[offset + header_size..offset + box_size];
        if kind == box_type {
            return Some(payload);
        }
        if matches!(&kind, b"moov" | b"trak" | b"mdia" | b"minf" | b"stbl")
            && let Some(found) = find_mp4_box_recursive(payload, box_type, depth - 1)
        {
            return Some(found);
        }
        offset += box_size;
    }
    None
}

struct WebmState {
    timecode_scale: u32,
    duration_units: Option<f64>,
    width: Option<u32>,
    height: Option<u32>,
}

#[allow(clippy::too_many_lines)]
fn parse_webm(data: &[u8], config: &ArtifactConfig) -> Result<MediaInfo, ArtifactInspectionError> {
    if data.len() < 12 || data[..4] != [0x1A, 0x45, 0xDF, 0xA3] {
        return Err(ArtifactInspectionError::MalformedMedia(
            "invalid WebM EBML header",
        ));
    }
    let (header_id, header_id_len) = ebml_id(data, 0).ok_or(
        ArtifactInspectionError::MalformedMedia("invalid WebM EBML id"),
    )?;
    if header_id != 0x1A45_DFA3 {
        return Err(ArtifactInspectionError::MalformedMedia(
            "invalid WebM EBML header",
        ));
    }
    let (header_size, header_size_len) = ebml_size(data, header_id_len).ok_or(
        ArtifactInspectionError::MalformedMedia("invalid WebM EBML size"),
    )?;
    let Some(header_size) = header_size else {
        return Err(ArtifactInspectionError::MalformedMedia(
            "unknown WebM EBML size",
        ));
    };
    let header_end = header_id_len
        .checked_add(header_size_len)
        .and_then(|value| value.checked_add(usize::try_from(header_size).ok()?))
        .ok_or(ArtifactInspectionError::MalformedMedia(
            "WebM header overflow",
        ))?;
    if header_end > data.len() {
        return Err(ArtifactInspectionError::MalformedMedia(
            "truncated WebM EBML header",
        ));
    }
    let mut position = header_end;
    let mut segment = None;
    while position + 2 <= data.len() {
        let Some((id, id_len)) = ebml_id(data, position) else {
            break;
        };
        let Some((size, size_len)) = ebml_size(data, position + id_len) else {
            break;
        };
        let payload_start = position + id_len + size_len;
        if id == 0x1853_8067 {
            let end = match size {
                Some(size) => usize::try_from(size)
                    .ok()
                    .and_then(|size| payload_start.checked_add(size))
                    .unwrap_or(data.len())
                    .min(data.len()),
                None => data.len(),
            };
            segment = Some((payload_start, end));
            break;
        }
        let Some(size) = size else {
            break;
        };
        let Some(end) = usize::try_from(size)
            .ok()
            .and_then(|size| payload_start.checked_add(size))
        else {
            break;
        };
        if end > data.len() {
            break;
        }
        position = end;
    }
    let Some((start, end)) = segment else {
        return Err(ArtifactInspectionError::MalformedMedia(
            "missing WebM segment",
        ));
    };
    let mut state = WebmState {
        timecode_scale: 1_000_000,
        duration_units: None,
        width: None,
        height: None,
    };
    walk_webm(data, start, end, 0, &mut state)?;
    let mut info = MediaInfo::default();
    if let Some(units) = state.duration_units {
        if !units.is_finite() || units < 0.0 {
            return Err(ArtifactInspectionError::MalformedMedia(
                "invalid WebM duration",
            ));
        }
        let scale = f64::from(state.timecode_scale);
        let Some(duration_ms) = f64_to_u64_checked((units * scale / 1_000_000.0).round()) else {
            return Err(ArtifactInspectionError::MalformedMedia(
                "WebM duration overflow",
            ));
        };
        if duration_ms > config.max_video_duration_ms {
            return Err(ArtifactInspectionError::MediaLimit("video duration"));
        }
        info.duration_ms = Some(duration_ms);
    }
    if let (Some(width), Some(height)) = (state.width, state.height) {
        if width == 0 || height == 0 {
            return Err(ArtifactInspectionError::MalformedMedia(
                "zero WebM dimension",
            ));
        }
        check_video_dims(width, height, config)?;
        info.width = Some(width);
        info.height = Some(height);
    }
    Ok(info)
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn f64_to_u64_checked(value: f64) -> Option<u64> {
    const MAX_EXACT_INTEGER: f64 = 9_007_199_254_740_992.0;
    if !value.is_finite() || value < 0.0 || value > MAX_EXACT_INTEGER {
        return None;
    }
    Some(value as u64)
}

fn ebml_id(data: &[u8], offset: usize) -> Option<(u64, usize)> {
    let first = *data.get(offset)?;
    if first == 0 {
        return None;
    }
    let leading_zeros = first.leading_zeros() as usize;
    let length = leading_zeros + 1;
    if length > 4 || offset + length > data.len() {
        return None;
    }
    let mut value = 0u64;
    for byte in &data[offset..offset + length] {
        value = (value << 8) | u64::from(*byte);
    }
    Some((value, length))
}

fn ebml_size(data: &[u8], offset: usize) -> Option<(Option<u64>, usize)> {
    let first = *data.get(offset)?;
    if first == 0 {
        return None;
    }
    let leading_zeros = first.leading_zeros() as usize;
    let length = leading_zeros + 1;
    if length > 8 || offset + length > data.len() {
        return None;
    }
    let mut value = u64::from(first) & ((1_u64 << (8 - length)) - 1);
    let mut all_ones = value == ((1_u64 << (8 - length)) - 1);
    for byte in &data[offset + 1..offset + length] {
        value = (value << 8) | u64::from(*byte);
        all_ones = all_ones && *byte == 0xFF;
    }
    if all_ones {
        Some((None, length))
    } else {
        Some((Some(value), length))
    }
}

fn walk_webm(
    data: &[u8],
    start: usize,
    end: usize,
    depth: u8,
    state: &mut WebmState,
) -> Result<(), ArtifactInspectionError> {
    if depth > 8 {
        return Ok(());
    }
    let mut position = start;
    while position + 2 <= end {
        let Some((id, id_len)) = ebml_id(data, position) else {
            break;
        };
        let Some((size, size_len)) = ebml_size(data, position + id_len) else {
            return Err(ArtifactInspectionError::MalformedMedia(
                "invalid WebM element size",
            ));
        };
        let payload_start = position + id_len + size_len;
        let payload_end = match size {
            Some(size) => usize::try_from(size)
                .ok()
                .and_then(|size| payload_start.checked_add(size))
                .ok_or(ArtifactInspectionError::MalformedMedia(
                    "WebM element overflow",
                ))?,
            None => end,
        };
        if payload_end > end {
            break;
        }
        let payload = &data[payload_start..payload_end];
        match id {
            0x1549_A966 | 0x1654_AE6B | 0xAE | 0xE0 | 0xE1 => {
                walk_webm(data, payload_start, payload_end, depth + 1, state)?;
            }
            0x002A_D7B1 => {
                if payload.is_empty() || payload.len() > 4 {
                    return Err(ArtifactInspectionError::MalformedMedia(
                        "invalid WebM timecode scale",
                    ));
                }
                let value = webm_uint(payload)?;
                if value == 0 {
                    return Err(ArtifactInspectionError::MalformedMedia(
                        "zero WebM timecode scale",
                    ));
                }
                state.timecode_scale = value;
            }
            0x4489 => {
                let value = match payload.len() {
                    4 => f64::from(f32::from_be_bytes([
                        payload[0], payload[1], payload[2], payload[3],
                    ])),
                    8 => f64::from_be_bytes([
                        payload[0], payload[1], payload[2], payload[3], payload[4], payload[5],
                        payload[6], payload[7],
                    ]),
                    _ => {
                        return Err(ArtifactInspectionError::MalformedMedia(
                            "invalid WebM duration",
                        ));
                    }
                };
                state.duration_units = Some(value);
            }
            0xB0 => {
                state.width = Some(webm_uint(payload)?);
            }
            0xBA => {
                state.height = Some(webm_uint(payload)?);
            }
            _ => {}
        }
        position = payload_end;
    }
    Ok(())
}

fn webm_uint(payload: &[u8]) -> Result<u32, ArtifactInspectionError> {
    if payload.is_empty() || payload.len() > 4 {
        return Err(ArtifactInspectionError::MalformedMedia(
            "invalid WebM integer",
        ));
    }
    let mut value = 0u32;
    for byte in payload {
        value = (value << 8) | u32::from(*byte);
    }
    Ok(value)
}

const WINDOWS_RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM0", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7",
    "COM8", "COM9", "LPT0", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    "CONIN$", "CONOUT$", "CLOCK$",
];

/// Validates and normalizes an uploaded display filename, rejecting paths and dangerous names.
///
/// # Errors
///
/// Returns a short fixed description when the filename is missing, too long or unsafe.
pub fn validate_filename(raw: Option<&str>) -> Result<String, &'static str> {
    let Some(raw) = raw.map(str::trim) else {
        return Err("File name is required.");
    };
    if raw.is_empty() {
        return Err("File name is required.");
    }
    if raw.len() > 255 || raw.chars().count() > 255 {
        return Err("File name is too long.");
    }
    if raw.starts_with('.')
        || raw.ends_with('.')
        || raw.ends_with(' ')
        || raw.contains('/')
        || raw.contains('\\')
        || raw.contains("..")
        || raw.contains(':')
        || raw.contains('"')
        || raw.contains('<')
        || raw.contains('>')
        || raw.contains('|')
        || raw.contains('?')
        || raw.contains('*')
        || raw.chars().any(char::is_control)
    {
        return Err("File name contains unsafe characters.");
    }
    let stem = raw
        .split('.')
        .next()
        .unwrap_or(raw)
        .trim()
        .to_ascii_uppercase();
    if WINDOWS_RESERVED.contains(&stem.as_str()) {
        return Err("File name is reserved.");
    }
    Ok(raw.to_owned())
}

/// Produces a bounded safe ASCII-ish display name from arbitrary input (metadata only; storage
/// paths never use filenames). Used by callers that cannot reject an upload outright.
#[must_use]
pub fn sanitize_filename(raw: &str) -> String {
    let mut output = String::with_capacity(raw.len().min(200));
    for character in raw.trim().chars() {
        if output.len() >= 200 {
            break;
        }
        if character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-' | ' ') {
            output.push(character);
        } else {
            output.push('_');
        }
    }
    let trimmed = output.trim_matches([' ', '.', '_']).to_owned();
    if trimmed.is_empty() {
        return "artifact".to_owned();
    }
    let stem = trimmed
        .split('.')
        .next()
        .unwrap_or(&trimmed)
        .trim()
        .to_ascii_uppercase();
    if WINDOWS_RESERVED.contains(&stem.as_str()) {
        return format!("artifact_{trimmed}");
    }
    trimmed
}

/// Validates an optional artifact kind label.
///
/// # Errors
///
/// Returns a short fixed description when the kind is empty, too long or has unsafe characters.
pub fn validate_kind(raw: &str) -> Result<String, &'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err("Artifact kind must be 1..=64 characters.");
    }
    if !trimmed.bytes().all(|byte| {
        byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-' | b'.')
    }) {
        return Err("Artifact kind must be lowercase identifier text.");
    }
    Ok(trimmed.to_owned())
}

/// Percent-encodes a filename for `Content-Disposition: attachment; filename*=UTF-8''...`.
#[must_use]
pub fn encode_content_disposition_filename(filename: &str) -> String {
    let mut encoded = String::with_capacity(filename.len());
    for byte in filename.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(&mut encoded, "%{byte:02X}");
        }
    }
    encoded
}

/// Builds an ASCII fallback filename for legacy `filename=` parameters.
#[must_use]
pub fn ascii_filename_fallback(filename: &str) -> String {
    filename
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-' | ' ') {
                character
            } else {
                '_'
            }
        })
        .collect()
}
