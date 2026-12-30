//! User-scoped local draft store under the app data directory.
//!
//! Layout: `<app data>/capture/drafts/v2-<owner hash>/<uuid>/draft.json` (revision, media digest,
//! pending study request and redacted v1 annotations/queue state) + immutable `media.bin`. Draft ids are strict
//! canonical UUIDs (no path components/traversal); files are bounded and never follow symlinks.
//! New Linux directories/files request 0700/0600. Existing exposed objects
//! stay untouched until the owner repairs them. Windows can migrate a legacy
//! DACL only on a verified, exclusively opened object owned by the current user.
//! Shared files cannot be adopted as private drafts. Secrets are redacted
//! before persistence and rejected when hidden in unknown top-level fields.

use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

#[cfg(windows)]
use atrium_windows_capture::privacy;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use super::base64;
use super::error::{CaptureCommandError, CaptureResult};
use super::limits::{MAX_DRAFTS, MAX_DRAFT_ANNOTATIONS, MAX_DRAFT_METADATA_BYTES};
use super::redaction::redact_json_value;
use crate::updater::sha256_hex;

mod directory;
use directory::Directory;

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
const RECOVERY_PREFIX: &str = "capture-recovery:v1:";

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
    pub revision: String,
    pub upload_active: bool,
    pub project_id: Option<String>,
    pub updated_at: String,
    pub kind: String,
    pub upload_state: String,
    pub title: String,
}

#[derive(Debug, Serialize)]
pub struct SavedDraftView {
    pub draft: Value,
    pub revision: String,
    pub upload_active: bool,
}

// Leave time for the HTTP exchange before the server forgets a key at 24 h.
const STUDY_REPLAY_MS: u64 = (24 * 60 - 5) * 60 * 1000;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PendingStudy {
    request_id: String,
    started_ms: u64,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum StudyOperation {
    Begin,
    ReplaceExpired,
    Confirm { request_id: String },
}

#[derive(Debug, Serialize)]
pub struct StudyRequestView {
    pub revision: String,
    pub request_id: String,
}

// Keep storage-only fields out of shared v1 evidence, bundles and HTTP requests.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredDraft {
    revision: String,
    media_sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pending_study: Option<PendingStudy>,
    draft: Value,
}

impl StoredDraft {
    fn summary(&self, upload_active: bool) -> DraftSummaryView {
        let text = |key: &str| self.draft[key].as_str().unwrap_or_default().to_owned();
        DraftSummaryView {
            draft_id: text("draft_id"),
            revision: self.revision.clone(),
            upload_active,
            project_id: self.draft["project_id"].as_str().map(str::to_owned),
            updated_at: text("updated_at"),
            kind: text("kind"),
            upload_state: text("upload_state"),
            title: text("page_title"),
        }
    }

    fn same_upload(&self, other: &Value) -> bool {
        [
            "project_id",
            "task_id",
            "kind",
            "url",
            "page_title",
            "summary",
            "media",
            "viewport",
            "annotations",
            "trace_json",
            "idempotency_key",
        ]
        .iter()
        .all(|&field| self.draft[field] == other[field])
    }

    // Compare the exact redacted payload about to leave Rust with the local
    // revision. Local paths, retry state and other editor fields stay private.
    fn matches_envelope(&self, envelope: &super::upload::UploadEnvelope) -> bool {
        let draft = &self.draft;
        if draft["idempotency_key"] != envelope.idempotency_key
            || self.media_sha256 != envelope.media_sha256
            || draft["trace_json"]
                .as_str()
                .map(|text| sha256_hex(text.as_bytes()))
                != envelope.trace_sha256
        {
            return false;
        }
        let mut metadata = serde_json::json!({
            "schema_version": 1, "source": "desktop", "source_client": "desktop",
            "kind": draft["kind"], "viewport": draft["viewport"], "annotations": draft["annotations"],
            "media": { "width": draft["media"]["width"], "height": draft["media"]["height"] },
        });
        for field in ["url", "page_title", "summary", "task_id"] {
            if draft[field].as_str().is_some_and(|s| !s.is_empty()) {
                metadata[field] = draft[field].clone();
            }
        }
        for field in ["duration_ms", "fps", "frame_count"] {
            if !draft["media"][field].is_null() {
                metadata["media"][field] = draft["media"][field].clone();
            }
        }
        serde_json::from_str::<Value>(&envelope.metadata_json).is_ok_and(|value| value == metadata)
    }
}

// Desktop is single-instance. All account stores share this lock for short local
// compare-and-write operations. No filesystem lock survives a process exit.
type Uploads = HashMap<PathBuf, UploadLease>;
const HANDOFF: Duration = Duration::from_secs(30);

#[derive(Debug)]
enum Phase {
    Reserved(Instant),
    Sending,
    Returned(Instant),
}

#[derive(Debug)]
struct UploadLease {
    window: String,
    revision: String,
    phase: Phase,
    receipt: Option<Value>,
}

impl UploadLease {
    fn active(&self) -> bool {
        match self.phase {
            Phase::Reserved(at) | Phase::Returned(at) => at.elapsed() < HANDOFF,
            Phase::Sending => true,
        }
    }
}

/// Bound the two IPC handoffs separately from the native HTTP request. A
/// suspended renderer cannot hold up the queue indefinitely after the response.
pub(super) struct UploadGuard {
    uploads: Arc<Mutex<Uploads>>,
    dir: PathBuf,
    revision: String,
    receipt: Option<Value>,
}

impl UploadGuard {
    pub(super) fn confirm(&mut self, receipt: Value) {
        self.receipt = Some(receipt);
    }
}

impl Drop for UploadGuard {
    fn drop(&mut self) {
        if let Ok(mut uploads) = self.uploads.lock() {
            if let Some(lease) = uploads.get_mut(&self.dir) {
                if lease.revision == self.revision && matches!(lease.phase, Phase::Sending) {
                    lease.receipt = self.receipt.take();
                    lease.phase = Phase::Returned(Instant::now());
                }
            }
        }
    }
}

/// Local draft store rooted under app data.
#[derive(Debug, Clone)]
pub struct DraftStore {
    root: PathBuf,
    app_data: PathBuf,
    limits: DraftLimits,
    uploads: Arc<Mutex<Uploads>>,
}

fn storage_error() -> CaptureCommandError {
    CaptureCommandError::new("draft_store_failed", "Local draft storage failed.")
}

fn changed() -> CaptureCommandError {
    CaptureCommandError::new(
        "draft_changed",
        "This draft has changed since it was opened.",
    )
}

fn busy() -> CaptureCommandError {
    CaptureCommandError::new("draft_busy", "This draft is already uploading.")
}

fn corrupt() -> CaptureCommandError {
    CaptureCommandError::new("invalid_draft", "Stored draft is corrupt.")
}

fn media_changed() -> CaptureCommandError {
    CaptureCommandError::new("draft_media_changed", "Draft media has changed.")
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

fn is_link(metadata: &fs::Metadata) -> bool {
    // On Windows a junction need not have the symlink file type.
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn check_not_symlink(path: &Path) -> CaptureResult<bool> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if is_link(&metadata) {
                Err(path_rejected())
            } else {
                Ok(true)
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(storage_error()),
    }
}

fn private_suffix(id: &str) -> bool {
    Uuid::parse_str(id).is_ok_and(|value| value.get_version_num() == 4 && value.to_string() == id)
}

fn temporary_file(name: &str) -> bool {
    name.strip_suffix(".tmp")
        .and_then(|base| {
            base.strip_prefix(".draft.json.")
                .or_else(|| base.strip_prefix(".media.bin."))
        })
        .is_some_and(private_suffix)
}

/// Never recurse into an unknown directory or delete unrecognised contents.
/// The store lock excludes concurrent file creation by another desktop window.
fn draft_files(dir: &Path) -> CaptureResult<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).map_err(|_| storage_error())? {
        let entry = entry.map_err(|_| storage_error())?;
        let filename = entry.file_name();
        let name = filename.to_str().ok_or_else(path_rejected)?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path).map_err(|_| storage_error())?;
        if !meta.is_file()
            || is_link(&meta)
            || !(matches!(name, DRAFT_FILE | MEDIA_FILE) || temporary_file(name))
        {
            return Err(path_rejected());
        }
        require_single_file(&meta)?;
        #[cfg(windows)]
        privacy::check_cleanup_file(&path).map_err(|_| storage_error())?;
        files.push(path);
    }
    Ok(files)
}

/// A crash after the directory rename, or a late sharing violation, can
/// leave a scratch directory. Retry only recognised private files on list.
fn clean_draft_files(dir: &Path, retired: bool) {
    let Ok(directory) = Directory::child(dir, false) else {
        return;
    };
    let Ok(files) = draft_files(&directory.path) else {
        return;
    };
    for path in files {
        if retired
            || path
                .file_name()
                .and_then(|f| f.to_str())
                .is_some_and(temporary_file)
        {
            #[cfg(windows)]
            let _ = privacy::remove_file(&path);
            #[cfg(not(windows))]
            let _ = fs::remove_file(path);
        }
    }
    drop(directory);
    if retired {
        #[cfg(windows)]
        let _ = privacy::remove_empty_directory(dir);
        #[cfg(not(windows))]
        let _ = fs::remove_dir(dir);
    }
}

fn require_single_file(metadata: &fs::Metadata) -> CaptureResult<()> {
    if !metadata.is_file() || is_link(metadata) {
        return Err(path_rejected());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if metadata.nlink() != 1 {
            return Err(path_rejected());
        }
    }
    #[cfg(target_os = "linux")]
    directory::private_file(metadata)?;
    Ok(())
}

fn private_reader(path: &Path) -> CaptureResult<fs::File> {
    let metadata = fs::symlink_metadata(path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            CaptureCommandError::new("draft_not_found", "Local draft was not found.")
        } else {
            storage_error()
        }
    })?;
    require_single_file(&metadata)?;
    #[cfg(windows)]
    let file = privacy::read_file(path).map_err(|_| storage_error())?;
    #[cfg(target_os = "linux")]
    let file = {
        use rustix::fs::{open, Mode, OFlags};
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        fs::File::from(open(path, flags, Mode::empty()).map_err(|_| storage_error())?)
    };
    #[cfg(not(any(windows, target_os = "linux")))]
    let file = fs::File::open(path).map_err(|_| storage_error())?;
    require_single_file(&file.metadata().map_err(|_| storage_error())?)?;
    Ok(file)
}

fn create_private_file(path: &Path) -> CaptureResult<fs::File> {
    #[cfg(windows)]
    return privacy::create_file(path).map_err(|_| storage_error());
    #[cfg(not(windows))]
    {
        let mut options = fs::OpenOptions::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options
            .create_new(true)
            .write(true)
            .open(path)
            .map_err(|_| storage_error())
    }
}

fn write_private_file(directory: &Directory, name: &str, bytes: &[u8]) -> CaptureResult<()> {
    let dir = &directory.path;
    let target = dir.join(name);
    check_not_symlink(&target)?;
    let temp = dir.join(format!(".{name}.{}.tmp", Uuid::new_v4()));
    let mut file = create_private_file(&temp)?;
    let result = (|| {
        require_single_file(&file.metadata().map_err(|_| storage_error())?)?;
        file.write_all(bytes).map_err(|_| storage_error())?;
        file.sync_all().map_err(|_| storage_error())?;
        drop(file);
        // A failed replace must leave the previous revision readable.
        if check_not_symlink(&target)? {
            drop(private_reader(&target)?);
        }
        fs::rename(&temp, &target).map_err(|_| storage_error())
    })();
    if result.is_err() {
        #[cfg(windows)]
        let _ = privacy::remove_file(&temp);
        #[cfg(not(windows))]
        let _ = fs::remove_file(&temp);
    }
    result
}

fn read_bounded(file: fs::File, max_bytes: usize) -> CaptureResult<Vec<u8>> {
    let metadata = file.metadata().map_err(|_| storage_error())?;
    if metadata.len() > max_bytes as u64 {
        return Err(CaptureCommandError::new(
            "draft_too_large",
            "Local draft exceeds the allowed size limit.",
        ));
    }
    let mut bytes = Vec::new();
    file.take(max_bytes as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| storage_error())?;
    if bytes.len() > max_bytes {
        return Err(CaptureCommandError::new(
            "draft_too_large",
            "Local draft exceeds the allowed size limit.",
        ));
    }
    Ok(bytes)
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
            app_data: app_data_dir,
            limits: DraftLimits::default(),
            uploads: Arc::default(),
        }
    }

    /// Old UUID directories have no trustworthy account attribution. They stay
    /// untouched at the root and are never enumerated by a signed-in account.
    pub(super) fn for_owner(&self, owner: &crate::identity::AccountScope) -> CaptureResult<Self> {
        let _access = self.access()?;
        let store = Self {
            root: self.root.join(format!("v2-{}", owner.storage_key())),
            ..self.clone()
        };
        store.ensure_root()?;
        Ok(store)
    }

    /// Creates a store at an explicit root with custom limits (tests/injection).
    #[must_use]
    pub fn with_limits(root: PathBuf, limits: DraftLimits) -> Self {
        Self {
            app_data: root.clone(),
            root,
            limits,
            uploads: Arc::default(),
        }
    }

    fn access(&self) -> CaptureResult<MutexGuard<'_, Uploads>> {
        let mut uploads = self.uploads.lock().map_err(|_| storage_error())?;
        // Expiration releases the window, but a verified result stays available
        // for local persistence even when the renderer was suspended.
        uploads.retain(|_, lease| lease.active() || lease.receipt.is_some());
        Ok(uploads)
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    #[must_use]
    pub fn limits(&self) -> &DraftLimits {
        &self.limits
    }

    fn ensure_root(&self) -> CaptureResult<Directory> {
        Directory::root(&self.app_data, &self.root)
    }

    // Keep the root alive until all path operations finish. Lease keys use
    // the logical path, never a descriptor number (which can be recycled).
    fn draft_dir(&self, draft_id: &str) -> CaptureResult<(Directory, PathBuf, PathBuf)> {
        let id = validate_draft_id(draft_id)?;
        let root = self.ensure_root()?;
        let dir = root.path.join(&id);
        Ok((root, dir, self.root.join(id)))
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
        match (
            object["kind"].as_str(),
            media.get("mime").and_then(Value::as_str),
        ) {
            (Some("screenshot"), Some("image/png"))
            | (Some("video"), Some("video/webm" | "video/mp4")) => {}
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
        let key = object
            .get("idempotency_key")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if key.is_empty()
            || key.len() > 200
            || key.trim() != key
            || key.chars().any(char::is_control)
        {
            return Err(invalid("Draft idempotency key is invalid."));
        }
        if key.starts_with(RECOVERY_PREFIX) && object["upload_state"] != "local" {
            return Err(invalid("Recovery copies must stay local."));
        }
        let receipt = object.get("receipt").unwrap_or(&Value::Null);
        if object["upload_state"] == "uploaded" {
            if ["capture_id", "round_id"].iter().any(|&field| {
                receipt[field]
                    .as_str()
                    .is_none_or(|id| validate_draft_id(id).is_err())
            }) {
                return Err(invalid("An uploaded draft needs a receipt."));
            }
        } else if !receipt.is_null() {
            return Err(invalid("Only uploaded drafts can have a receipt."));
        }
        Ok(())
    }

    fn count_drafts(&self, root: &Path) -> CaptureResult<usize> {
        let entries = fs::read_dir(root).map_err(|_| storage_error())?;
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

    fn redact_metadata(&self, object: serde_json::Map<String, Value>) -> CaptureResult<Value> {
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
        Ok(Value::Object(redacted_object))
    }

    fn media_bound(&self, draft: &Value) -> usize {
        if draft["kind"] == "screenshot" {
            self.limits.max_image_bytes
        } else {
            self.limits.max_video_bytes
        }
    }

    fn read_metadata(&self, dir: &Path) -> CaptureResult<StoredDraft> {
        self.open_record(dir).map(|(saved, _, _)| saved)
    }

    fn open_record(&self, dir: &Path) -> CaptureResult<(StoredDraft, fs::File, Directory)> {
        let directory = Directory::child(dir, true)?;
        let bytes = read_bounded(
            private_reader(&directory.path.join(DRAFT_FILE))?,
            self.limits.max_metadata_bytes,
        )?;
        let saved: StoredDraft = serde_json::from_slice(&bytes).map_err(|_| corrupt())?;
        let object = saved.draft.as_object().ok_or_else(corrupt)?;
        self.validate_draft_fields(object)?;
        if saved.draft["draft_id"].as_str() != dir.file_name().and_then(|id| id.to_str())
            || object.contains_key("media_data_url")
            || validate_draft_id(&saved.revision).is_err()
            || saved.pending_study.as_ref().is_some_and(|study| {
                saved.draft["upload_state"] != "uploaded"
                    || validate_draft_id(&study.request_id).is_err()
            })
            || saved.media_sha256.len() != 64
            || !saved.media_sha256.bytes().all(|c| c.is_ascii_hexdigit())
        {
            return Err(corrupt());
        }
        let file = private_reader(&directory.path.join(MEDIA_FILE))?;
        let media = file.metadata().map_err(|_| corrupt())?;
        if Some(media.len()) != saved.draft["media"]["size_bytes"].as_u64()
            || media.len() > self.media_bound(&saved.draft) as u64
        {
            return Err(media_changed());
        }
        Ok((saved, file, directory))
    }

    fn create_record(&self, dir: &Path, media: &[u8], metadata: &[u8]) -> CaptureResult<()> {
        if self.count_drafts(dir.parent().ok_or_else(path_rejected)?)? >= self.limits.max_drafts {
            return Err(CaptureCommandError::new(
                "draft_quota_exceeded",
                "Local draft storage is full. Delete a draft and try again.",
            ));
        }
        // A crash cannot expose one half of a new record or consume a draft slot.
        let staging = dir.with_file_name(format!(".creating-{}", Uuid::new_v4()));
        directory::create(&staging)?;
        let result = (|| {
            let directory = Directory::child(&staging, true)?;
            write_private_file(&directory, MEDIA_FILE, media)?;
            write_private_file(&directory, DRAFT_FILE, metadata)?;
            drop(directory);
            fs::rename(&staging, dir).map_err(|_| storage_error())
        })();
        if result.is_err() {
            clean_draft_files(&staging, true);
        }
        result
    }

    /// Create-only. An update always needs the revision observed by the caller.
    pub fn save_draft(&self, draft: Value) -> CaptureResult<DraftSummaryView> {
        self.save_revision("", draft, None)
    }

    pub fn save_revision(
        &self,
        window: &str,
        draft: Value,
        expected: Option<&str>,
    ) -> CaptureResult<DraftSummaryView> {
        let Value::Object(mut object) = draft else {
            return Err(corrupt());
        };
        self.validate_draft_fields(&object)?;
        let media = match object.remove("media_data_url") {
            Some(Value::String(url)) => {
                let parsed = self.parse_media_data_url(&url)?;
                if object["media"]["mime"] != parsed.mime
                    || object["media"]["size_bytes"].as_u64() != Some(parsed.bytes.len() as u64)
                {
                    return Err(CaptureCommandError::new(
                        "invalid_draft",
                        "Draft media does not match metadata.",
                    ));
                }
                Some(parsed.bytes)
            }
            None if expected.is_some() => None,
            _ => {
                return Err(CaptureCommandError::new(
                    "invalid_draft",
                    "Draft media is required.",
                ))
            }
        };
        let digest = media.as_deref().map(sha256_hex);
        let draft = self.redact_metadata(object)?;
        let mut uploads = self.access()?;
        let (_root, dir, key) = self.draft_dir(draft["draft_id"].as_str().ok_or_else(corrupt)?)?;
        let uploading = draft["upload_state"] == "uploading";
        let (media_sha256, existing) = match (check_not_symlink(&dir)?, expected) {
            (false, None) if !uploading && draft["upload_state"] != "uploaded" => {
                (digest.ok_or_else(corrupt)?, None)
            }
            (true, Some(revision)) => {
                let (previous, _media, directory) = self.open_record(&dir)?;
                if previous.revision != revision || previous.draft["upload_state"] == "uploaded" {
                    return Err(changed());
                }
                let lease = uploads.get(&key);
                if lease.is_some_and(|lease| {
                    (lease.active() && lease.window != window)
                        || uploading
                        || matches!(lease.phase, Phase::Sending)
                }) {
                    return Err(busy());
                }
                if previous.draft["media"] != draft["media"]
                    || previous.draft["kind"] != draft["kind"]
                    || digest.is_some_and(|hash| hash != previous.media_sha256)
                {
                    return Err(media_changed());
                }
                let was_uploading = previous.draft["upload_state"] == "uploading";
                let confirmed = lease
                    .filter(|entry| entry.revision == revision)
                    .and_then(|entry| entry.receipt.as_ref());
                if previous.draft["idempotency_key"] != draft["idempotency_key"]
                    || (uploading
                        && (previous.draft["upload_state"] != "queued" || window.is_empty()))
                    || (draft["upload_state"] == "uploaded" && !was_uploading)
                    || confirmed != draft.get("receipt").filter(|value| !value.is_null())
                    || ((uploading || was_uploading) && !previous.same_upload(&draft))
                {
                    return Err(changed());
                }
                (previous.media_sha256, Some(directory))
            }
            _ => return Err(changed()),
        };
        let record = StoredDraft {
            revision: Uuid::new_v4().to_string(),
            media_sha256,
            pending_study: None,
            draft,
        };
        let metadata = self.encode_record(&record)?;
        if let Some(directory) = existing {
            write_private_file(&directory, DRAFT_FILE, &metadata)?;
        } else {
            self.create_record(&dir, media.as_deref().ok_or_else(corrupt)?, &metadata)?;
        }
        if uploading {
            uploads.insert(
                key,
                UploadLease {
                    window: window.to_owned(),
                    revision: record.revision.clone(),
                    phase: Phase::Reserved(Instant::now()),
                    receipt: None,
                },
            );
        } else {
            uploads.remove(&key);
        }
        Ok(record.summary(uploading))
    }

    /// Reserve a single key before starting the POST. Only its confirmation or
    /// explicit replacement after expiry can retire it. The uploaded evidence,
    /// receipt and media never pass through an editor-supplied update.
    pub(super) fn study_request(
        &self,
        draft_id: &str,
        capture_id: &str,
        expected: &str,
        operation: StudyOperation,
        now_ms: u64,
    ) -> CaptureResult<StudyRequestView> {
        let _access = self.access()?;
        let (_root, dir, _) = self.draft_dir(draft_id)?;
        if !check_not_symlink(&dir)? {
            return Err(changed());
        }
        let (mut saved, _media, directory) = self.open_record(&dir)?;
        if saved.revision != expected
            || saved.draft["upload_state"] != "uploaded"
            || saved.draft["receipt"]["capture_id"] != capture_id
        {
            return Err(changed());
        }
        let request_id = match operation {
            StudyOperation::Confirm { request_id } => {
                if saved
                    .pending_study
                    .take()
                    .is_none_or(|p| p.request_id != request_id)
                {
                    return Err(changed());
                }
                request_id
            }
            StudyOperation::Begin | StudyOperation::ReplaceExpired => {
                let replace = matches!(operation, StudyOperation::ReplaceExpired);
                if let Some(pending) = &saved.pending_study {
                    let fresh = now_ms
                        .checked_sub(pending.started_ms)
                        .is_some_and(|age| age < STUDY_REPLAY_MS);
                    if fresh && !replace {
                        return Ok(StudyRequestView {
                            revision: saved.revision,
                            request_id: pending.request_id.clone(),
                        });
                    }
                    if !replace {
                        return Err(CaptureCommandError::new(
                            "study_replay_expired",
                            "Check Studio before creating a new study.",
                        ));
                    }
                    if fresh {
                        return Err(changed());
                    }
                } else if replace {
                    return Err(changed());
                }
                let id = Uuid::new_v4().to_string();
                saved.pending_study = Some(PendingStudy {
                    request_id: id.clone(),
                    started_ms: now_ms,
                });
                id
            }
        };
        saved.revision = Uuid::new_v4().to_string();
        write_private_file(&directory, DRAFT_FILE, &self.encode_record(&saved)?)?;
        Ok(StudyRequestView {
            revision: saved.revision,
            request_id,
        })
    }

    fn encode_record(&self, record: &StoredDraft) -> CaptureResult<Vec<u8>> {
        let metadata = serde_json::to_vec(record).map_err(|_| corrupt())?;
        if metadata.len() > self.limits.max_metadata_bytes {
            return Err(CaptureCommandError::new(
                "draft_too_large",
                "Draft metadata exceeds the allowed size limit.",
            ));
        }
        Ok(metadata)
    }

    /// The caller can send exactly once for a reservation, only from the initiating window.
    pub(super) fn begin_upload(
        &self,
        window: &str,
        id: &str,
        revision: &str,
        request: &super::upload::UploadRequest,
        envelope: &super::upload::UploadEnvelope,
    ) -> CaptureResult<UploadGuard> {
        let mut uploads = self.access()?;
        let (_root, dir, key) = self.draft_dir(id)?;
        let lease = uploads.get_mut(&key).ok_or_else(changed)?;
        if lease.revision != revision {
            return Err(changed());
        }
        if lease.window != window || !matches!(lease.phase, Phase::Reserved(_)) {
            return Err(busy());
        }
        let saved = self.read_metadata(&dir)?;
        if saved.revision != revision
            || saved.draft["upload_state"] != "uploading"
            || saved.draft["project_id"] != request.project_id
            || saved.draft["task_id"].as_str() != request.task_id.as_deref()
            || saved.draft["idempotency_key"] != request.idempotency_key
            || saved.draft["media"]["mime"] != request.media_mime
            || !saved.matches_envelope(envelope)
        {
            return Err(changed());
        }
        lease.phase = Phase::Sending;
        Ok(UploadGuard {
            uploads: self.uploads.clone(),
            dir: key,
            revision: revision.to_owned(),
            receipt: None,
        })
    }

    pub fn load_draft(&self, draft_id: &str) -> CaptureResult<Option<Value>> {
        Ok(self.load_revision(draft_id)?.map(|record| record.draft))
    }

    pub fn load_revision(&self, draft_id: &str) -> CaptureResult<Option<SavedDraftView>> {
        let (mut saved, upload_active, media) = {
            let mut uploads = self.access()?;
            let (_root, dir, key) = self.draft_dir(draft_id)?;
            if !check_not_symlink(&dir)? {
                return Ok(None);
            }
            let (mut saved, media, directory) = self.open_record(&dir)?;
            let lease = uploads
                .get(&key)
                .filter(|entry| entry.revision == saved.revision);
            let active = lease.is_some_and(UploadLease::active);
            if let Some(receipt) = lease
                .filter(|_| !active)
                .and_then(|entry| entry.receipt.as_ref())
            {
                // A different window is recovering an interrupted handoff.
                // Use the native confirmation instead of resending the upload.
                saved.draft["receipt"] = receipt.clone();
                saved.draft["upload_state"] = Value::from("uploaded");
                saved.draft["retry_count"] = Value::from(0);
                saved.draft["last_error"] = Value::Null;
                saved.draft["next_attempt_at"] = Value::Null;
                saved.draft["updated_at"] =
                    Value::from(super::format_unix_ms_rfc3339(super::unix_ms_now()));
                saved.revision = Uuid::new_v4().to_string();
                write_private_file(&directory, DRAFT_FILE, &self.encode_record(&saved)?)?;
                uploads.remove(&key);
            }
            (saved, active, media)
        };
        let bytes = read_bounded(media, self.media_bound(&saved.draft))?;
        if sha256_hex(&bytes) != saved.media_sha256 {
            return Err(media_changed());
        }
        let mime = saved.draft["media"]["mime"].as_str().ok_or_else(corrupt)?;
        validate_media_magic(mime, &bytes)?;
        saved.draft["media_data_url"] =
            Value::String(format!("data:{mime};base64,{}", base64::encode(&bytes)));
        Ok(Some(SavedDraftView {
            draft: saved.draft,
            revision: saved.revision,
            upload_active,
        }))
    }

    /// Lists persisted draft summaries sorted by most recently updated first.
    pub fn list_drafts(&self) -> CaptureResult<Vec<DraftSummaryView>> {
        let uploads = self.access()?;
        let root = self.ensure_root()?;
        let entries = fs::read_dir(&root.path).map_err(|_| storage_error())?;
        let mut summaries = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            if name
                .strip_prefix(".creating-")
                .or_else(|| name.strip_prefix(".deleting-"))
                .is_some_and(private_suffix)
            {
                clean_draft_files(&root.path.join(name), true);
                continue;
            }
            if validate_draft_id(name).is_err() {
                continue;
            }
            let dir = root.path.join(name);
            match fs::symlink_metadata(&dir) {
                Ok(metadata) if metadata.is_dir() && !is_link(&metadata) => {}
                _ => continue,
            }
            if let Ok(saved) = self.read_metadata(&dir) {
                clean_draft_files(&dir, false);
                let active = uploads
                    .get(&self.root.join(name))
                    .is_some_and(|lease| lease.revision == saved.revision && lease.active());
                summaries.push(saved.summary(active));
            }
        }
        summaries.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| b.draft_id.cmp(&a.draft_id))
        });
        summaries.truncate(self.limits.max_drafts);
        Ok(summaries)
    }

    /// Idempotent for a missing directory, but never removes a newer revision.
    pub fn delete_draft(
        &self,
        window: &str,
        draft_id: &str,
        expected: Option<&str>,
    ) -> CaptureResult<()> {
        let mut uploads = self.access()?;
        let (_root, dir, key) = self.draft_dir(draft_id)?;
        if !check_not_symlink(&dir)? {
            return Ok(());
        }
        let (saved, media, directory) = self.open_record(&dir)?;
        drop(media);
        if Some(saved.revision.as_str()) != expected {
            return Err(changed());
        }
        if uploads
            .get(&key)
            .is_some_and(|lease| lease.active() && lease.window != window)
        {
            return Err(busy());
        }
        // Never start unlinking files from a live draft. On Windows, test both
        // files for incompatible sharing modes before retiring the directory.
        let files = draft_files(&directory.path)?;
        #[cfg(windows)]
        for path in &files {
            if fs::symlink_metadata(path)
                .map_err(|_| storage_error())?
                .permissions()
                .readonly()
            {
                return Err(storage_error());
            }
            privacy::check_delete(path).map_err(|_| storage_error())?;
        }
        drop(files);
        drop(directory);
        let retired = dir.with_file_name(format!(".deleting-{}", Uuid::new_v4()));
        fs::rename(&dir, &retired).map_err(|_| storage_error())?;
        uploads.remove(&key);
        clean_draft_files(&retired, true);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn parent_links_and_writable_parents_are_rejected_without_chmod() {
        use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
        let fixture = tempfile::tempdir().unwrap();
        let parent = fixture.path().join("real");
        fs::create_dir(&parent).unwrap();
        let alias = fixture.path().join("alias");
        symlink(&parent, &alias).unwrap();
        assert!(DraftStore::new(alias.join("app")).list_drafts().is_err());
        assert!(!parent.join("app").exists());
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o777)).unwrap();
        assert!(DraftStore::new(parent.clone()).list_drafts().is_err());
        assert_eq!(parent.metadata().unwrap().mode() & 0o777, 0o777);
        assert!(!parent.join("capture").exists());
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o755)).unwrap();
        let store = DraftStore::new(parent.clone());
        store.list_drafts().unwrap();
        assert_eq!(parent.metadata().unwrap().mode() & 0o777, 0o755);
        for path in [parent.join("capture"), store.root().to_owned()] {
            fs::set_permissions(&path, fs::Permissions::from_mode(0o770)).unwrap();
            assert!(store.list_drafts().is_err());
            assert_eq!(path.metadata().unwrap().mode() & 0o777, 0o770);
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        }
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn exposed_draft_objects_require_owner_repair() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let fixture = tempfile::tempdir().unwrap();
        let store = DraftStore::new(fixture.path().to_owned());
        let id = Uuid::new_v4().to_string();
        let draft = json!({
            "schema_version":1,"draft_id":id,"kind":"screenshot","source":"desktop",
            "media":{"mime":"image/png","size_bytes":8,"width":1,"height":1},
            "media_data_url":"data:image/png;base64,iVBORw0KGgo=",
            "annotations":[],"upload_state":"local","idempotency_key":id
        });
        let saved = store.save_draft(draft.clone()).unwrap();
        let dir = store.root().join(&id);
        for path in [dir.clone(), dir.join(DRAFT_FILE), dir.join(MEDIA_FILE)] {
            let original = path.metadata().unwrap().permissions();
            let exposed = original.mode() & 0o777 | 0o040;
            fs::set_permissions(&path, fs::Permissions::from_mode(exposed)).unwrap();
            assert!(store.list_drafts().unwrap().is_empty());
            assert!(store.load_revision(&id).is_err());
            assert!(store
                .save_revision("hub", draft.clone(), Some(&saved.revision))
                .is_err());
            assert!(store
                .delete_draft("hub", &id, Some(&saved.revision))
                .is_err());
            assert_eq!(path.metadata().unwrap().mode() & 0o777, exposed);
            fs::set_permissions(path, original).unwrap();
            assert_eq!(
                store.load_revision(&id).unwrap().unwrap().revision,
                saved.revision
            );
        }
        // Simulate a rename after opening a revision. The pinned directory
        // and media still refer to that revision; a new lookup rejects the link.
        let (_root, pinned, _) = store.draft_dir(&id).unwrap();
        let (_, media, directory) = store.open_record(&pinned).unwrap();
        let moved = fixture.path().join("moved");
        fs::rename(&dir, &moved).unwrap();
        let other = fixture.path().join("other");
        directory::create(&other).unwrap();
        std::os::unix::fs::symlink(&other, &dir).unwrap();
        assert!(store.load_revision(&id).is_err());
        write_private_file(&directory, DRAFT_FILE, b"updated").unwrap();
        assert_eq!(fs::read(moved.join(DRAFT_FILE)).unwrap(), b"updated");
        assert!(!other.join(DRAFT_FILE).exists());
        fs::remove_file(moved.join(MEDIA_FILE)).unwrap();
        assert_eq!(read_bounded(media, 8).unwrap(), b"\x89PNG\r\n\x1a\n");
    }

    #[cfg(any(target_os = "linux", windows))]
    #[test]
    fn interrupted_cleanup_preserves_linked_objects_and_their_siblings() {
        let fixture = std::env::temp_dir().join(format!("cleanup-{}", Uuid::new_v4()));
        let store = DraftStore::with_limits(fixture.clone(), DraftLimits::default());
        store.list_drafts().unwrap();
        let dir = store.root().join(format!(".deleting-{}", Uuid::new_v4()));
        directory::create(&dir).unwrap();
        create_private_file(&dir.join(DRAFT_FILE))
            .unwrap()
            .write_all(b"keep")
            .unwrap();
        fs::hard_link(dir.join(DRAFT_FILE), dir.join(MEDIA_FILE)).unwrap();
        store.list_drafts().unwrap();
        assert_eq!(fs::read(dir.join(MEDIA_FILE)).unwrap(), b"keep");
        assert_eq!(fs::read(dir.join(DRAFT_FILE)).unwrap(), b"keep");
        fs::remove_file(dir.join(MEDIA_FILE)).unwrap();
        store.list_drafts().unwrap();
        assert!(!dir.exists());
        fs::remove_dir_all(fixture).unwrap();
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn shared_files_cannot_be_listed_reopened_replaced_or_retired_as_private_drafts() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("privacy-{}", Uuid::new_v4()));
        let store = DraftStore::with_limits(root.clone(), DraftLimits::default());
        let id = Uuid::new_v4().to_string();
        let draft = json!({
            "schema_version": 1, "draft_id": id, "source":"desktop", "kind":"screenshot",
            "project_id": Uuid::new_v4(), "annotations":[], "receipt":null,
            "upload_state":"queued", "idempotency_key":format!("desktop-capture:{id}"),
            "media_data_url":"data:image/png;base64,iVBORw0KGgo=",
            "media":{"mime":"image/png", "size_bytes":8, "width":1, "height":1}
        });
        let revision = store.save_draft(draft.clone()).unwrap().revision;
        // Create the external link outside any store operation. Holding the
        // root guard here would block CreateHardLinkW at the destination.
        let dir = root.join(&id);
        for name in [DRAFT_FILE, MEDIA_FILE] {
            let shared = root.join("other");
            let original = fs::read(dir.join(name)).unwrap();
            fs::hard_link(dir.join(name), &shared).unwrap();
            assert!(store.list_drafts().unwrap().is_empty(), "{name}");
            assert!(store.load_revision(&id).is_err());
            assert!(store
                .save_revision("hub", draft.clone(), Some(&revision))
                .is_err());
            assert!(store.delete_draft("hub", &id, Some(&revision)).is_err());
            assert_eq!(fs::read(&shared).unwrap(), original);
            assert_eq!(fs::read(dir.join(name)).unwrap(), original);
            fs::remove_file(shared).unwrap();
            assert_eq!(
                store.load_revision(&id).unwrap().unwrap().revision,
                revision
            );
        }
        store.delete_draft("hub", &id, Some(&revision)).unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn pending_study_survives_restart_refuses_unsafe_replay_and_preserves_a_failed_write() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("study-{}", Uuid::new_v4()));
        let store = DraftStore::with_limits(root.clone(), DraftLimits::default());
        let id = Uuid::new_v4().to_string();
        let capture = Uuid::new_v4().to_string();
        let media = b"\x89PNG\r\n\x1a\n";
        let original = StoredDraft {
            revision: Uuid::new_v4().to_string(),
            media_sha256: sha256_hex(media),
            pending_study: None,
            draft: json!({
                "schema_version":1,"draft_id":id,"kind":"screenshot","source":"desktop",
                "media":{"mime":"image/png","size_bytes":8,"width":1,"height":1},
                "project_id":Uuid::new_v4(),"annotations":[],"upload_state":"uploaded",
                "idempotency_key":format!("desktop-capture:{id}"),
                "receipt":{"capture_id":capture, "round_id":Uuid::new_v4()},
            }),
        };
        let (_root, dir, _) = store.draft_dir(&id).unwrap();
        let encoded = store.encode_record(&original).unwrap();
        store.create_record(&dir, media, &encoded).unwrap();
        let mut constrained = store.clone();
        constrained.limits.max_metadata_bytes = encoded.len();
        let start = 1_000;
        assert_eq!(
            constrained
                .study_request(
                    &id,
                    &capture,
                    &original.revision,
                    StudyOperation::Begin,
                    start
                )
                .unwrap_err()
                .code,
            "draft_too_large"
        );
        assert_eq!(fs::read(dir.join(DRAFT_FILE)).unwrap(), encoded);
        let first = store
            .study_request(
                &id,
                &capture,
                &original.revision,
                StudyOperation::Begin,
                start,
            )
            .unwrap();
        drop(store);
        let reopened = DraftStore::with_limits(root.clone(), DraftLimits::default());
        let attempt = |op, now| reopened.study_request(&id, &capture, &first.revision, op, now);
        let boundary = start + STUDY_REPLAY_MS;
        let replay = attempt(StudyOperation::Begin, boundary - 1).unwrap();
        assert_eq!(replay.request_id, first.request_id);
        assert_eq!(replay.revision, first.revision);
        for now in [start - 1, boundary, boundary + 86_400_000] {
            assert_eq!(
                attempt(StudyOperation::Begin, now).unwrap_err().code,
                "study_replay_expired"
            );
        }
        let next = attempt(StudyOperation::ReplaceExpired, boundary).unwrap();
        assert_ne!(next.request_id, first.request_id);
        assert_ne!(next.revision, first.revision);
        assert_eq!(
            attempt(
                StudyOperation::Confirm {
                    request_id: first.request_id
                },
                boundary
            )
            .unwrap_err()
            .code,
            "draft_changed"
        );
        assert_eq!(reopened.read_metadata(&dir).unwrap().draft, original.draft);
        assert_eq!(fs::read(dir.join(MEDIA_FILE)).unwrap(), media);
        reopened
            .delete_draft("hub", &id, Some(&next.revision))
            .unwrap();
        drop(_root);
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn a_verified_receipt_survives_expired_handoff_and_reopens_without_requeueing() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("handoff-{}", Uuid::new_v4()));
        let store = DraftStore::with_limits(root.clone(), DraftLimits::default());
        let id = Uuid::new_v4().to_string();
        let mut draft = json!({
            "schema_version": 1, "draft_id": id, "source":"desktop", "kind":"screenshot",
            "project_id": Uuid::new_v4(), "task_id":null, "annotations":[], "receipt":null,
            "upload_state":"queued", "idempotency_key":format!("desktop-capture:{id}"),
            "media_data_url":"data:image/png;base64,iVBORw0KGgo=",
            "media":{"mime":"image/png", "size_bytes":8, "width":1, "height":1}
        });
        let queued = store.save_draft(draft.clone()).unwrap();
        draft["upload_state"] = json!("uploading");
        let sent = store
            .save_revision("capture", draft, Some(&queued.revision))
            .unwrap();
        let receipt = json!({
            "capture_id":"0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e30",
            "round_id":"0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e31",
            "round_number":1, "submitted_at":"2026-12-16T10:00:05.000Z",
        });
        let dir = store.root().join(&id);
        let mut guard = UploadGuard {
            uploads: store.uploads.clone(),
            dir: dir.clone(),
            revision: sent.revision.clone(),
            receipt: None,
        };
        store.access().unwrap().get_mut(&dir).unwrap().phase = Phase::Sending;
        guard.confirm(receipt.clone());
        drop(guard);
        assert!(store.load_revision(&id).unwrap().unwrap().upload_active);
        store.access().unwrap().get_mut(&dir).unwrap().phase =
            Phase::Returned(Instant::now() - HANDOFF);
        assert!(!store.list_drafts().unwrap()[0].upload_active);
        // The metadata fits before the receipt but cannot be replaced with
        // the larger result yet. Another reader must still get the receipt.
        let mut constrained = store.clone();
        let before = fs::read(dir.join(DRAFT_FILE)).unwrap();
        constrained.limits.max_metadata_bytes = before.len();
        assert_eq!(
            constrained.load_revision(&id).unwrap_err().code,
            "draft_too_large"
        );
        assert_eq!(fs::read(dir.join(DRAFT_FILE)).unwrap(), before);
        assert_eq!(
            store.access().unwrap()[&dir].receipt.as_ref(),
            Some(&receipt)
        );
        let recovered = store.clone().load_revision(&id).unwrap().unwrap();
        assert!(!recovered.upload_active);
        assert_ne!(recovered.revision, sent.revision);
        assert_eq!(recovered.draft["receipt"], receipt);
        assert_eq!(recovered.draft["upload_state"], "uploaded");
        assert!(store.access().unwrap().is_empty());
        let reopened = DraftStore::with_limits(root.clone(), DraftLimits::default());
        assert_eq!(reopened.load_draft(&id).unwrap().unwrap(), recovered.draft);
        reopened
            .delete_draft("hub", &id, Some(&recovered.revision))
            .unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn both_renderer_handoffs_expire_and_the_network_phase_stays_owned_until_return() {
        let store = DraftStore::new(PathBuf::from("unused"));
        let dir = PathBuf::from("draft");
        let lease = |phase| UploadLease {
            revision: "current".into(),
            window: "capture".into(),
            phase,
            receipt: None,
        };
        let past = Instant::now() - HANDOFF;
        for phase in [Phase::Reserved(past), Phase::Returned(past)] {
            store.access().unwrap().insert(dir.clone(), lease(phase));
            assert!(store.access().unwrap().is_empty());
        }
        let guard = |revision: &str| UploadGuard {
            dir: dir.clone(),
            uploads: store.uploads.clone(),
            revision: revision.to_owned(),
            receipt: None,
        };
        store
            .access()
            .unwrap()
            .insert(dir.clone(), lease(Phase::Sending));
        drop(guard("old"));
        assert!(matches!(
            store.access().unwrap()[&dir].phase,
            Phase::Sending
        ));
        drop(guard("current"));
        assert!(matches!(
            store.access().unwrap()[&dir].phase,
            Phase::Returned(_)
        ));
    }
}
