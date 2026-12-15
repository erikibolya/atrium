//! Minimal bounded local artifact blob storage (P2-07).
//!
//! Storage is content-addressed by `sha256:<hex>` under a configured root, with server-generated
//! keys `sha256/<aa>/<bb>/<hex>`. User filenames are never used for paths; containment is checked
//! with canonical paths and symlink rejection on every read/write. Full retention, quotas,
//! sanitized previews and blob-store replacement are P4-01.

use std::fmt;
use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::PathBuf;

use uuid::Uuid;

/// Environment variable configuring the artifact storage root directory.
pub const ARTIFACT_ROOT_ENV: &str = "ATRIUM_ARTIFACT_ROOT";
/// Environment variable configuring the maximum artifact upload size in bytes.
pub const ARTIFACT_MAX_BYTES_ENV: &str = "ATRIUM_ARTIFACT_MAX_BYTES";
/// Default maximum artifact upload size (10 MiB).
pub const DEFAULT_ARTIFACT_MAX_BYTES: u64 = 10 * 1024 * 1024;

/// Artifact store configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactConfig {
    /// Root directory under which content-addressed blobs are stored.
    pub root: PathBuf,
    /// Maximum accepted artifact byte size.
    pub max_bytes: u64,
}

impl ArtifactConfig {
    /// Creates an explicit configuration (used by tests and server composition).
    #[must_use]
    pub fn new(root: impl Into<PathBuf>, max_bytes: u64) -> Self {
        Self {
            root: root.into(),
            max_bytes: max_bytes.max(1),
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
        let root = lookup(ARTIFACT_ROOT_ENV)
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
            .map_or_else(
                || std::env::temp_dir().join("atrium-artifacts"),
                PathBuf::from,
            );
        let max_bytes = lookup(ARTIFACT_MAX_BYTES_ENV)
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(DEFAULT_ARTIFACT_MAX_BYTES);
        Self { root, max_bytes }
    }
}

impl Default for ArtifactConfig {
    fn default() -> Self {
        Self::from_env()
    }
}

/// Errors returned by the minimal artifact blob store. Messages never contain user paths or
/// storage internals; details are logged through the redacted logger.
#[derive(Debug)]
pub enum ArtifactStoreError {
    /// Filesystem operation failed.
    Io(std::io::Error),
    /// Storage key/hash was malformed.
    InvalidKey,
    /// A path escaped the configured root or was a symlink.
    UnsafePath,
}

impl fmt::Display for ArtifactStoreError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(_) => formatter.write_str("artifact storage IO operation failed"),
            Self::InvalidKey => formatter.write_str("artifact storage key is invalid"),
            Self::UnsafePath => formatter.write_str("artifact path containment check failed"),
        }
    }
}

impl std::error::Error for ArtifactStoreError {}

impl From<std::io::Error> for ArtifactStoreError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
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
        drop(file);
        fs::remove_file(&probe)?;
        Ok(())
    }

    /// Stores `bytes` under the server-generated content-addressed key for `sha256_hex`.
    ///
    /// `sha256_hex` is the 64 lowercase hex digits without the `sha256:` prefix.
    ///
    /// # Errors
    ///
    /// Returns [`ArtifactStoreError`] for malformed keys, containment failures or IO errors.
    pub fn store_blob(&self, sha256_hex: &str, bytes: &[u8]) -> Result<String, ArtifactStoreError> {
        validate_hex_hash(sha256_hex)?;
        let root = self.canonical_root()?;
        let storage_key = format!(
            "sha256/{}/{}/{}",
            &sha256_hex[0..2],
            &sha256_hex[2..4],
            sha256_hex
        );
        let target = root
            .join("sha256")
            .join(&sha256_hex[0..2])
            .join(&sha256_hex[2..4])
            .join(sha256_hex);
        let parent = target.parent().ok_or(ArtifactStoreError::UnsafePath)?;
        fs::create_dir_all(parent)?;
        let canonical_parent = fs::canonicalize(parent)?;
        if !canonical_parent.starts_with(&root) {
            return Err(ArtifactStoreError::UnsafePath);
        }
        if let Ok(metadata) = fs::symlink_metadata(&target) {
            if metadata.file_type().is_symlink() || !metadata.is_file() {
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
                if metadata.file_type().is_symlink() || !metadata.is_file() {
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

    /// Reads a stored blob after validating the key format and root containment.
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
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(ArtifactStoreError::UnsafePath);
        }
        Ok(fs::read(&canonical)?)
    }
}

fn validate_hex_hash(hex: &str) -> Result<(), ArtifactStoreError> {
    if hex.len() != 64
        || !hex
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err(ArtifactStoreError::InvalidKey);
    }
    Ok(())
}

fn validate_storage_key(key: &str) -> Result<(), ArtifactStoreError> {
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
        || first.len() != 2
        || second.len() != 2
        || !first
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        || !second
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        || validate_hex_hash(hex).is_err()
        || first != &hex[0..2]
        || second != &hex[2..4]
    {
        return Err(ArtifactStoreError::InvalidKey);
    }
    Ok(())
}

/// Detects an allowlisted MIME type from bytes, never trusting the client `Content-Type`.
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

const WINDOWS_RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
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
            let _ = write!(encoded, "%{byte:02X}");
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
