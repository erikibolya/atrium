//! User-scoped local draft store under the app data directory.
//!
//! Layout: `<app data>/capture/drafts/v2-<owner hash>/<uuid>/draft.json` (redacted schema v1 metadata incl.
//! annotations/queue state) + `media.bin` (magic-checked PNG/WebM/MP4). Draft ids are strict
//! canonical UUIDs (no path components/traversal); files are bounded and never follow symlinks;
//! directories get user-only permissions on Unix (on Windows the per-user `%APPDATA%` root ACL is
//! inherited; explicit DACL tightening is a documented manual follow-up). Secrets are redacted
//! before persistence and rejected when hidden in unknown top-level fields.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use super::base64;
use super::error::{CaptureCommandError, CaptureResult};
use super::limits::{MAX_DRAFTS, MAX_DRAFT_ANNOTATIONS, MAX_DRAFT_METADATA_BYTES};
use super::redaction::redact_json_value;

/// Maximum metadata bytes accepted by the draft store by default.
pub const DEFAULT_MAX_METADATA_BYTES: usize = MAX_DRAFT_METADATA_BYTES;
/// Maximum draft image/media bytes by default.
pub const DEFAULT_MAX_IMAGE_BYTES: usize = 25 * 1024 * 1024;
/// Maximum video bytes by default.
pub const DEFAULT_MAX_VIDEO_BYTES: usize = 500 * 1024 * 1024;
/// Maximum trace JSON bytes by default.
pub const DEFAULT_MAX_TRACE_BYTES: usize = 5 * 1024 * 1024;
/// Maximum annotations per draft by default.
pub const DEFAULT_MAX_ANNOTATIONS: usize = MAX_DRAFT_ANNOTATIONS;
/// Maximum drafts stored before quota rejection by default.
pub const DEFAULT_MAX_DRAFTS: usize = MAX_DRAFTS;

const MEDIA_FILE: &str = "media.bin";
const DRAFT_FILE: &str = "draft.json";

const ALLOWED_DRAFT_KEYS: &[&str] = &[
    "schema_version",
    "draft_id",
    "created_at",
    "updated_at",
    "kind",
    "source",
    "project_id",
    "task_id",
    "url",
    "page_title",
    "viewport",
    "media",
    "annotations",
    "summary",
    "capture_mode",
    "capture_source_id",
    "capture_source_name",
    "media_data_url",
    "trace_json",
    "upload_state",
    "idempotency_key",
    "retry_count",
    "next_attempt_at",
    "last_error",
    "receipt",
];

/// Configurable bounds for the draft store (tests use smaller limits).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftLimits {
    pub max_metadata_bytes: usize,
    pub max_image_bytes: usize,
    pub max_video_bytes: usize,
    pub max_trace_bytes: usize,
    pub max_annotations: usize,
    pub max_drafts: usize,
}

impl Default for DraftLimits {
    fn default() -> Self {
        Self {
            max_metadata_bytes: DEFAULT_MAX_METADATA_BYTES,
            max_image_bytes: DEFAULT_MAX_IMAGE_BYTES,
            max_video_bytes: DEFAULT_MAX_VIDEO_BYTES,
            max_trace_bytes: DEFAULT_MAX_TRACE_BYTES,
            max_annotations: DEFAULT_MAX_ANNOTATIONS,
            max_drafts: DEFAULT_MAX_DRAFTS,
        }
    }
}

/// Draft list summary returned to the WebView (no media bytes).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftSummaryView {
    pub draft_id: String,
    pub updated_at: String,
    pub kind: String,
    pub upload_state: String,
    pub title: String,
}

/// Local draft store rooted under app data.
#[derive(Debug, Clone)]
pub struct DraftStore {
    root: PathBuf,
    limits: DraftLimits,
}

fn storage_error() -> CaptureCommandError {
    CaptureCommandError::new("draft_store_failed", "Local draft storage failed.")
}

fn path_rejected() -> CaptureCommandError {
    CaptureCommandError::new("path_rejected", "Draft path is outside the allowed store.")
}

/// Validates a canonical lowercase hyphenated UUID (strict draft id; rejects traversal etc.).
pub fn validate_draft_id(raw: &str) -> CaptureResult<String> {
    if raw.len() != 36 || raw.chars().any(|ch| ch.is_ascii_uppercase()) {
        return Err(CaptureCommandError::new(
            "invalid_draft_id",
            "Draft identifier is invalid.",
        ));
    }
    let parsed = Uuid::parse_str(raw).map_err(|_| {
        CaptureCommandError::new("invalid_draft_id", "Draft identifier is invalid.")
    })?;
    let canonical = parsed.hyphenated().to_string();
    if canonical != raw {
        return Err(CaptureCommandError::new(
            "invalid_draft_id",
            "Draft identifier is invalid.",
        ));
    }
    Ok(canonical)
}

fn check_not_symlink(path: &Path) -> CaptureResult<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() {
                Err(path_rejected())
            } else {
                Ok(())
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(storage_error()),
    }
}

fn set_dir_permissions(path: &Path) -> CaptureResult<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let permissions = fs::Permissions::from_mode(0o700);
        fs::set_permissions(path, permissions).map_err(|_| storage_error())?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}

fn set_file_permissions(path: &Path) -> CaptureResult<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let permissions = fs::Permissions::from_mode(0o600);
        fs::set_permissions(path, permissions).map_err(|_| storage_error())?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}

fn write_private_file(dir: &Path, name: &str, bytes: &[u8]) -> CaptureResult<()> {
    let target = dir.join(name);
    check_not_symlink(&target)?;
    let temp = dir.join(format!(".{name}.tmp"));
    check_not_symlink(&temp)?;
    let _ = fs::remove_file(&temp);
    {
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temp)
            .map_err(|_| storage_error())?;
        file.write_all(bytes).map_err(|_| storage_error())?;
        file.sync_all().map_err(|_| storage_error())?;
    }
    set_file_permissions(&temp)?;
    if target.exists() {
        check_not_symlink(&target)?;
        fs::remove_file(&target).map_err(|_| storage_error())?;
    }
    fs::rename(&temp, &target).map_err(|_| storage_error())?;
    Ok(())
}

fn read_bounded(path: &Path, max_bytes: usize) -> CaptureResult<Vec<u8>> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(CaptureCommandError::new(
                "draft_not_found",
                "Local draft was not found.",
            ));
        }
        Err(_) => return Err(storage_error()),
    };
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(path_rejected());
    }
    if metadata.len() > max_bytes as u64 {
        return Err(CaptureCommandError::new(
            "draft_too_large",
            "Local draft exceeds the allowed size limit.",
        ));
    }
    let bytes = fs::read(path).map_err(|_| storage_error())?;
    if bytes.len() > max_bytes {
        return Err(CaptureCommandError::new(
            "draft_too_large",
            "Local draft exceeds the allowed size limit.",
        ));
    }
    Ok(bytes)
}

fn parse_draft_object(value: &Value) -> CaptureResult<serde_json::Map<String, Value>> {
    let Some(object) = value.as_object() else {
        return Err(CaptureCommandError::new(
            "invalid_draft",
            "Draft must be a JSON object.",
        ));
    };
    Ok(object.clone())
}

struct ParsedMediaDataUrl {
    mime: String,
    bytes: Vec<u8>,
}

fn validate_media_magic(mime: &str, bytes: &[u8]) -> CaptureResult<()> {
    let magic_ok = match mime {
        "image/png" => bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]),
        "video/webm" => bytes.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]),
        "video/mp4" => bytes.len() >= 12 && &bytes[4..8] == b"ftyp",
        _ => false,
    };
    if !magic_ok {
        return Err(CaptureCommandError::new(
            "invalid_media",
            "Draft media bytes do not match the declared MIME type.",
        ));
    }
    Ok(())
}

impl DraftStore {
    /// Creates a store at `<app_data_dir>/capture/drafts`.
    #[must_use]
    pub fn new(app_data_dir: PathBuf) -> Self {
        Self {
            root: app_data_dir.join("capture").join("drafts"),
            limits: DraftLimits::default(),
        }
    }

    /// Old UUID directories have no trustworthy account attribution. They stay
    /// untouched at the root and are never enumerated by a signed-in account.
    pub(super) fn for_owner(&self, owner: &crate::identity::AccountScope) -> CaptureResult<Self> {
        if let Some(parent) = self.root.parent() {
            check_not_symlink(parent)?;
        }
        let root = self
            .canonical_root()?
            .join(format!("v2-{}", owner.storage_key()));
        check_not_symlink(&root)?;
        Ok(Self::with_limits(root, self.limits.clone()))
    }

    /// Creates a store at an explicit root with custom limits (tests/injection).
    #[must_use]
    pub fn with_limits(root: PathBuf, limits: DraftLimits) -> Self {
        Self { root, limits }
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    #[must_use]
    pub fn limits(&self) -> &DraftLimits {
        &self.limits
    }

    fn ensure_root(&self) -> CaptureResult<()> {
        check_not_symlink(&self.root)?;
        fs::create_dir_all(&self.root).map_err(|_| storage_error())?;
        let metadata = fs::symlink_metadata(&self.root).map_err(|_| storage_error())?;
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err(path_rejected());
        }
        set_dir_permissions(&self.root)?;
        Ok(())
    }

    fn canonical_root(&self) -> CaptureResult<PathBuf> {
        self.ensure_root()?;
        fs::canonicalize(&self.root).map_err(|_| storage_error())
    }

    fn draft_dir(&self, draft_id: &str) -> CaptureResult<PathBuf> {
        let id = validate_draft_id(draft_id)?;
        let canonical_root = self.canonical_root()?;
        let dir = canonical_root.join(&id);
        if dir.exists() || fs::symlink_metadata(&dir).is_ok() {
            check_not_symlink(&dir)?;
            let canonical_dir = fs::canonicalize(&dir).map_err(|_| storage_error())?;
            if !canonical_dir.starts_with(&canonical_root) || canonical_dir == canonical_root {
                return Err(path_rejected());
            }
            Ok(dir)
        } else {
            Ok(dir)
        }
    }

    fn parse_media_data_url(&self, data_url: &str) -> CaptureResult<ParsedMediaDataUrl> {
        let Some(rest) = data_url.strip_prefix("data:") else {
            return Err(CaptureCommandError::new(
                "invalid_media",
                "Draft media must be a base64 data URL.",
            ));
        };
        let Some((mime, encoded)) = rest.split_once(";base64,") else {
            return Err(CaptureCommandError::new(
                "invalid_media",
                "Draft media must be a base64 data URL.",
            ));
        };
        let allowed = matches!(mime, "image/png" | "video/webm" | "video/mp4");
        if !allowed {
            return Err(CaptureCommandError::new(
                "invalid_media",
                "Draft media MIME type is not allowed.",
            ));
        }
        let max_bytes = match mime {
            "image/png" => self.limits.max_image_bytes,
            _ => self.limits.max_video_bytes,
        };
        if encoded.len() > max_bytes.div_ceil(3) * 4 + 4 {
            return Err(CaptureCommandError::new(
                "payload_too_large",
                "Draft media exceeds the allowed size limit.",
            ));
        }
        let bytes = base64::decode(encoded).map_err(|_| {
            CaptureCommandError::new("invalid_media", "Draft media base64 is invalid.")
        })?;
        if bytes.is_empty() || bytes.len() > max_bytes {
            return Err(CaptureCommandError::new(
                "payload_too_large",
                "Draft media exceeds the allowed size limit.",
            ));
        }
        validate_media_magic(mime, &bytes)?;
        Ok(ParsedMediaDataUrl {
            mime: mime.to_string(),
            bytes,
        })
    }

    fn validate_draft_fields(&self, object: &serde_json::Map<String, Value>) -> CaptureResult<()> {
        let invalid = |message: &'static str| CaptureCommandError::new("invalid_draft", message);
        for key in object.keys() {
            if !ALLOWED_DRAFT_KEYS.contains(&key.as_str()) {
                return Err(CaptureCommandError::new(
                    "invalid_draft",
                    "Draft contains an unknown field.",
                ));
            }
        }
        if object.get("schema_version").and_then(Value::as_u64) != Some(1) {
            return Err(invalid("Draft schema_version must be 1."));
        }
        if object.get("source").and_then(Value::as_str) != Some("desktop") {
            return Err(invalid("Draft source must be desktop."));
        }
        let Some(draft_id) = object.get("draft_id").and_then(Value::as_str) else {
            return Err(invalid("Draft id is required."));
        };
        validate_draft_id(draft_id)?;
        match object.get("kind").and_then(Value::as_str) {
            Some("screenshot") | Some("video") => {}
            _ => return Err(invalid("Draft kind is invalid.")),
        }
        match object.get("upload_state").and_then(Value::as_str) {
            Some("local") | Some("queued") | Some("uploading") | Some("uploaded")
            | Some("failed") => {}
            _ => return Err(invalid("Draft upload state is invalid.")),
        }
        let Some(media) = object.get("media").and_then(Value::as_object) else {
            return Err(invalid("Draft media metadata is required."));
        };
        match media.get("mime").and_then(Value::as_str) {
            Some("image/png") | Some("video/webm") | Some("video/mp4") => {}
            _ => return Err(invalid("Draft media MIME is invalid.")),
        }
        for key in ["width", "height", "size_bytes"] {
            if media
                .get(key)
                .and_then(Value::as_u64)
                .is_none_or(|value| value == 0)
            {
                return Err(invalid("Draft media dimensions/size are invalid."));
            }
        }
        let Some(annotations) = object.get("annotations").and_then(Value::as_array) else {
            return Err(invalid("Draft annotations must be an array."));
        };
        if annotations.len() > self.limits.max_annotations {
            return Err(invalid("Draft has too many annotations."));
        }
        if object
            .get("idempotency_key")
            .and_then(Value::as_str)
            .is_none_or(|key| key.is_empty() || key.len() > 200)
        {
            return Err(invalid("Draft idempotency key is invalid."));
        }
        Ok(())
    }

    fn count_drafts(&self) -> CaptureResult<usize> {
        let entries = fs::read_dir(&self.root).map_err(|_| storage_error())?;
        let mut count = 0;
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            if validate_draft_id(name).is_ok() {
                count += 1;
            }
        }
        Ok(count)
    }

    /// Redacts, validates, magic-checks and persists a draft. Returns its summary.
    pub fn save_draft(&self, draft: Value) -> CaptureResult<DraftSummaryView> {
        let mut object = parse_draft_object(&draft)?;
        self.validate_draft_fields(&object)?;
        let draft_id = object
            .get("draft_id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let media_data_url = object
            .remove("media_data_url")
            .and_then(|value| value.as_str().map(str::to_string))
            .ok_or_else(|| {
                CaptureCommandError::new("invalid_draft", "Draft media data URL is required.")
            })?;
        let parsed_media = self.parse_media_data_url(&media_data_url)?;
        let media = object
            .get("media")
            .and_then(Value::as_object)
            .ok_or_else(|| CaptureCommandError::new("invalid_draft", "Draft media is required."))?;
        let declared_mime = media
            .get("mime")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if declared_mime != parsed_media.mime {
            return Err(CaptureCommandError::new(
                "invalid_draft",
                "Draft media MIME does not match media bytes.",
            ));
        }
        let declared_size = media.get("size_bytes").and_then(Value::as_u64).unwrap_or(0);
        if declared_size != parsed_media.bytes.len() as u64 {
            return Err(CaptureCommandError::new(
                "invalid_draft",
                "Draft media size does not match media bytes.",
            ));
        }
        let mut redacted_trace_serialized: Option<String> = None;
        if let Some(trace) = object.get("trace_json").and_then(Value::as_str) {
            if trace.len() > self.limits.max_trace_bytes {
                return Err(CaptureCommandError::new(
                    "invalid_draft",
                    "Draft trace exceeds the trace size limit.",
                ));
            }
            let parsed: Value = serde_json::from_str(trace).map_err(|_| {
                CaptureCommandError::new("invalid_draft", "Draft trace JSON is invalid.")
            })?;
            if !parsed.is_object() {
                return Err(CaptureCommandError::new(
                    "invalid_draft",
                    "Draft trace JSON must be an object.",
                ));
            }
            let redacted_trace = redact_json_value(&parsed);
            let serialized = serde_json::to_string(&redacted_trace).map_err(|_| {
                CaptureCommandError::new("invalid_draft", "Draft trace could not be serialized.")
            })?;
            if serialized.len() > self.limits.max_trace_bytes {
                return Err(CaptureCommandError::new(
                    "invalid_draft",
                    "Draft trace exceeds the trace size limit.",
                ));
            }
            redacted_trace_serialized = Some(serialized);
        }
        // Redact all free text and sensitive keys before persistence.
        let redacted_value = redact_json_value(&Value::Object(object));
        let serde_json::Value::Object(mut redacted_object) = redacted_value else {
            return Err(CaptureCommandError::new(
                "invalid_draft",
                "Draft must be a JSON object.",
            ));
        };
        if let Some(trace) = redacted_trace_serialized {
            redacted_object.insert("trace_json".to_string(), Value::String(trace));
        }
        let metadata_bytes = serde_json::to_vec(&redacted_object).map_err(|_| {
            CaptureCommandError::new("invalid_draft", "Draft could not be serialized.")
        })?;
        if metadata_bytes.len() > self.limits.max_metadata_bytes {
            return Err(CaptureCommandError::new(
                "draft_too_large",
                "Draft metadata exceeds the allowed size limit.",
            ));
        }

        self.ensure_root()?;
        let dir = self.draft_dir(&draft_id)?;
        let existing = dir.exists();
        if !existing && self.count_drafts()? >= self.limits.max_drafts {
            return Err(CaptureCommandError::new(
                "draft_quota_exceeded",
                "Local draft storage is full. Delete a draft and try again.",
            ));
        }
        fs::create_dir_all(&dir).map_err(|_| storage_error())?;
        check_not_symlink(&dir)?;
        set_dir_permissions(&dir)?;
        write_private_file(&dir, MEDIA_FILE, &parsed_media.bytes)?;
        write_private_file(&dir, DRAFT_FILE, &metadata_bytes)?;

        let summary = DraftSummaryView {
            draft_id,
            updated_at: redacted_object
                .get("updated_at")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            kind: redacted_object
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("screenshot")
                .to_string(),
            upload_state: redacted_object
                .get("upload_state")
                .and_then(Value::as_str)
                .unwrap_or("local")
                .to_string(),
            title: redacted_object
                .get("page_title")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
        };
        Ok(summary)
    }

    /// Loads a draft by id and reattaches its media data URL. Returns `None` when missing.
    pub fn load_draft(&self, draft_id: &str) -> CaptureResult<Option<Value>> {
        let id = validate_draft_id(draft_id)?;
        self.ensure_root()?;
        let dir = self.draft_dir(&id)?;
        if !dir.exists() {
            return Ok(None);
        }
        let metadata_bytes = read_bounded(&dir.join(DRAFT_FILE), self.limits.max_metadata_bytes)?;
        let mut value: Value = serde_json::from_slice(&metadata_bytes)
            .map_err(|_| CaptureCommandError::new("invalid_draft", "Stored draft is corrupt."))?;
        let Some(object) = value.as_object_mut() else {
            return Err(CaptureCommandError::new(
                "invalid_draft",
                "Stored draft is corrupt.",
            ));
        };
        let mime = object
            .get("media")
            .and_then(Value::as_object)
            .and_then(|media| media.get("mime"))
            .and_then(Value::as_str)
            .unwrap_or("image/png")
            .to_string();
        let max_media = if mime == "image/png" {
            self.limits.max_image_bytes
        } else {
            self.limits.max_video_bytes
        };
        let media_bytes = read_bounded(&dir.join(MEDIA_FILE), max_media)?;
        validate_media_magic(&mime, &media_bytes)?;
        let data_url = format!("data:{mime};base64,{}", base64::encode(&media_bytes));
        object.insert("media_data_url".to_string(), Value::String(data_url));
        Ok(Some(value))
    }

    /// Lists persisted draft summaries sorted by most recently updated first.
    pub fn list_drafts(&self) -> CaptureResult<Vec<DraftSummaryView>> {
        self.ensure_root()?;
        let canonical_root = self.canonical_root()?;
        let entries = fs::read_dir(&self.root).map_err(|_| storage_error())?;
        let mut summaries = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            if validate_draft_id(name).is_err() {
                continue;
            }
            let dir = canonical_root.join(name);
            match fs::symlink_metadata(&dir) {
                Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {}
                _ => continue,
            }
            let Ok(bytes) = read_bounded(&dir.join(DRAFT_FILE), self.limits.max_metadata_bytes)
            else {
                continue;
            };
            let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
                continue;
            };
            let Some(object) = value.as_object() else {
                continue;
            };
            let Some(draft_id) = object.get("draft_id").and_then(Value::as_str) else {
                continue;
            };
            summaries.push(DraftSummaryView {
                draft_id: draft_id.to_string(),
                updated_at: object
                    .get("updated_at")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                kind: object
                    .get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or("screenshot")
                    .to_string(),
                upload_state: object
                    .get("upload_state")
                    .and_then(Value::as_str)
                    .unwrap_or("local")
                    .to_string(),
                title: object
                    .get("page_title")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            });
        }
        summaries.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| b.draft_id.cmp(&a.draft_id))
        });
        summaries.truncate(self.limits.max_drafts);
        Ok(summaries)
    }

    /// Deletes a draft directory (idempotent when missing; rejects traversal/symlinks).
    pub fn delete_draft(&self, draft_id: &str) -> CaptureResult<()> {
        let id = validate_draft_id(draft_id)?;
        self.ensure_root()?;
        let dir = self.draft_dir(&id)?;
        if !dir.exists() {
            check_not_symlink(&dir)?;
            return Ok(());
        }
        check_not_symlink(&dir)?;
        let canonical_root = self.canonical_root()?;
        let canonical_dir = fs::canonicalize(&dir).map_err(|_| storage_error())?;
        if !canonical_dir.starts_with(&canonical_root) || canonical_dir == canonical_root {
            return Err(path_rejected());
        }
        fs::remove_dir_all(&dir).map_err(|_| storage_error())?;
        Ok(())
    }
}
