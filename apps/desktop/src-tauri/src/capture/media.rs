//! Capture source/snapshot/video types, validation and injectable backend traits.
//!
//! Windows uses GDI and Linux requests a fresh desktop portal grant. Unsupported
//! backends fail closed. Video needs explicit consent + start/stop/cancel.

use serde::{Deserialize, Serialize};
use std::sync::{atomic::AtomicBool, Arc};

use super::base64;
use super::error::{CaptureCommandError, CaptureResult};
use super::geometry::{self, RectF};
use super::limits::{
    MAX_IMAGE_BYTES, MAX_THUMBNAIL_BYTES, MAX_THUMBNAIL_HEIGHT, MAX_THUMBNAIL_WIDTH,
    MAX_VIDEO_BYTES,
};

/// Validate a capture source identifier (`[A-Za-z0-9._:-]{1,64}`).
pub fn validate_source_id(value: &str) -> CaptureResult<()> {
    if value.is_empty()
        || value.len() > 64
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b':' | b'-'))
    {
        return Err(CaptureCommandError::new(
            "invalid_request",
            "Source identifier is invalid.",
        ));
    }
    Ok(())
}

/// Validates capture source metadata from a backend before returning it to the WebView.
pub fn validate_source_info(source: &CaptureSourceInfo) -> CaptureResult<()> {
    validate_source_id(&source.id)?;
    if source.kind != "screen" && source.kind != "window" {
        return Err(CaptureCommandError::new(
            "invalid_source",
            "Capture source kind is invalid.",
        ));
    }
    if source.title.is_empty()
        || source.title.chars().count() > 200
        || source.title.chars().any(char::is_control)
    {
        return Err(CaptureCommandError::new(
            "invalid_source",
            "Capture source title is invalid.",
        ));
    }
    geometry::validate_rect(source.bounds, "Source bounds")?;
    geometry::validate_scale_factor(source.scale_factor)?;
    if let Some(preview) = source.preview_data_url.as_deref() {
        if preview.len() > 2 * 1024 * 1024 || !preview.starts_with("data:image/") {
            return Err(CaptureCommandError::new(
                "invalid_source",
                "Capture source preview is invalid.",
            ));
        }
    }
    Ok(())
}

/// Display/window source exposed to the Capture window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaptureSourceInfo {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub bounds: RectF,
    pub scale_factor: f64,
    pub primary: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_data_url: Option<String>,
}

/// Snapshot capture request (`mode` screen/window/region + optional source/region).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct SnapshotRequest {
    pub mode: String,
    #[serde(default)]
    pub source_id: Option<String>,
    #[serde(default)]
    pub region: Option<RectF>,
}

/// Validates a snapshot request strictly (no traversal/control input reaches backends).
pub fn validate_snapshot_request(request: &SnapshotRequest) -> CaptureResult<()> {
    match request.mode.as_str() {
        "screen" | "window" | "region" => {}
        _ => {
            return Err(CaptureCommandError::new(
                "invalid_request",
                "Capture mode must be screen, window or region.",
            ));
        }
    }
    if let Some(source_id) = request.source_id.as_deref() {
        validate_source_id(source_id)?;
    }
    if request.mode == "region" {
        match request.region {
            Some(region) => {
                geometry::validate_normalized_region(region).map_err(|_| {
                    CaptureCommandError::new(
                        "invalid_request",
                        "Region must be normalized within [0, 1] with positive size.",
                    )
                })?;
            }
            None => {
                return Err(CaptureCommandError::new(
                    "invalid_request",
                    "Region mode requires a normalized region.",
                ));
            }
        }
    } else if let Some(region) = request.region {
        geometry::validate_normalized_region(region).map_err(|_| {
            CaptureCommandError::new(
                "invalid_request",
                "Region must be normalized within [0, 1] with positive size.",
            )
        })?;
    }
    Ok(())
}

/// Live thumbnail request for one specific screen/window source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThumbnailRequest {
    pub source_id: String,
}

/// Validates a thumbnail request strictly.
pub fn validate_thumbnail_request(request: &ThumbnailRequest) -> CaptureResult<()> {
    validate_source_id(&request.source_id)
}

/// Raw bounded source thumbnail returned by a backend.
#[derive(Debug, Clone, PartialEq)]
pub struct CapturedThumbnail {
    pub mime: String,
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub source_id: String,
    pub source_name: String,
    pub kind: String,
}

impl CapturedThumbnail {
    /// Validates output bounds, PNG magic and source metadata.
    pub fn validate(&self) -> CaptureResult<()> {
        if self.mime != "image/png" {
            return Err(CaptureCommandError::new(
                "invalid_capture",
                "Only PNG thumbnails are supported.",
            ));
        }
        if self.width == 0 || self.height == 0 {
            return Err(CaptureCommandError::new(
                "invalid_capture",
                "Thumbnail dimensions must be positive.",
            ));
        }
        if self.width > MAX_THUMBNAIL_WIDTH || self.height > MAX_THUMBNAIL_HEIGHT {
            return Err(CaptureCommandError::new(
                "capture_too_large",
                "Thumbnail dimensions exceed the allowed limit.",
            ));
        }
        if self.bytes.is_empty() || self.bytes.len() as u64 > MAX_THUMBNAIL_BYTES {
            return Err(CaptureCommandError::new(
                "payload_too_large",
                "Thumbnail exceeds the 512 KiB cap.",
            ));
        }
        if !self
            .bytes
            .starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a])
        {
            return Err(CaptureCommandError::new(
                "invalid_capture",
                "Thumbnail bytes are not a PNG image.",
            ));
        }
        validate_source_id(&self.source_id)?;
        if self.kind != "screen" && self.kind != "window" {
            return Err(CaptureCommandError::new(
                "invalid_capture",
                "Thumbnail source kind is invalid.",
            ));
        }
        if self.source_name.is_empty()
            || self.source_name.chars().count() > 200
            || self.source_name.chars().any(char::is_control)
        {
            return Err(CaptureCommandError::new(
                "invalid_capture",
                "Thumbnail source name is invalid.",
            ));
        }
        Ok(())
    }

    /// Converts a validated thumbnail into the WebView view.
    pub fn to_view(&self, captured_at: String) -> CaptureResult<CaptureThumbnailView> {
        self.validate()?;
        Ok(CaptureThumbnailView {
            source_id: self.source_id.clone(),
            source_name: self.source_name.clone(),
            kind: self.kind.clone(),
            mime: self.mime.clone(),
            width: self.width,
            height: self.height,
            size_bytes: self.bytes.len() as u64,
            image_data_url: data_url(&self.mime, &self.bytes),
            captured_at,
        })
    }
}

/// WebView-facing live source thumbnail payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaptureThumbnailView {
    pub source_id: String,
    pub source_name: String,
    pub kind: String,
    pub mime: String,
    pub width: u32,
    pub height: u32,
    pub size_bytes: u64,
    pub image_data_url: String,
    pub captured_at: String,
}

/// Raw frozen screenshot returned by a backend.
#[derive(Debug, Clone, PartialEq)]
pub struct CapturedImage {
    pub mime: String,
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub logical_width: u32,
    pub logical_height: u32,
    pub scale_factor: f64,
    pub mode: String,
    pub source_id: Option<String>,
    pub source_name: String,
}

impl CapturedImage {
    /// Validates size/dimensions/MIME/PNG magic of a backend screenshot.
    pub fn validate(&self) -> CaptureResult<()> {
        if self.mime != "image/png" {
            return Err(CaptureCommandError::new(
                "invalid_capture",
                "Only PNG screenshots are supported.",
            ));
        }
        if self.width == 0
            || self.height == 0
            || self.logical_width == 0
            || self.logical_height == 0
        {
            return Err(CaptureCommandError::new(
                "invalid_capture",
                "Capture dimensions must be positive.",
            ));
        }
        if self.bytes.is_empty() || self.bytes.len() as u64 > MAX_IMAGE_BYTES {
            return Err(CaptureCommandError::new(
                "payload_too_large",
                "Screenshot exceeds the 25 MiB cap.",
            ));
        }
        if !self
            .bytes
            .starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a])
        {
            return Err(CaptureCommandError::new(
                "invalid_capture",
                "Screenshot bytes are not a PNG image.",
            ));
        }
        geometry::validate_scale_factor(self.scale_factor)?;
        match self.mode.as_str() {
            "screen" | "window" | "region" => {}
            _ => {
                return Err(CaptureCommandError::new(
                    "invalid_capture",
                    "Capture mode is invalid.",
                ));
            }
        }
        if let Some(source_id) = self.source_id.as_deref() {
            validate_source_id(source_id)?;
        }
        if self.source_name.chars().count() > 200 || self.source_name.chars().any(char::is_control)
        {
            return Err(CaptureCommandError::new(
                "invalid_capture",
                "Capture source name is invalid.",
            ));
        }
        Ok(())
    }

    /// Converts a validated image into the WebView snapshot view.
    pub fn to_view(&self, id: String, captured_at: String) -> CaptureResult<CaptureSnapshotView> {
        self.validate()?;
        Ok(CaptureSnapshotView {
            id,
            mode: self.mode.clone(),
            source_id: self.source_id.clone(),
            source_name: self.source_name.clone(),
            mime: self.mime.clone(),
            width: self.width,
            height: self.height,
            logical_width: self.logical_width,
            logical_height: self.logical_height,
            scale_factor: self.scale_factor,
            size_bytes: self.bytes.len() as u64,
            image_data_url: data_url(&self.mime, &self.bytes),
            captured_at,
        })
    }
}

/// WebView-facing frozen snapshot payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaptureSnapshotView {
    pub id: String,
    pub mode: String,
    pub source_id: Option<String>,
    pub source_name: String,
    pub mime: String,
    pub width: u32,
    pub height: u32,
    pub logical_width: u32,
    pub logical_height: u32,
    pub scale_factor: f64,
    pub size_bytes: u64,
    pub image_data_url: String,
    pub captured_at: String,
}

/// Builds a base64 data URL from validated MIME + bytes.
#[must_use]
pub fn data_url(mime: &str, bytes: &[u8]) -> String {
    format!("data:{mime};base64,{}", base64::encode(bytes))
}

/// A separate system picker is independent of the screenshot source list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VideoSourcePicker {
    Windows,
}

/// Video caps returned to the UI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VideoCapabilities {
    pub available: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_picker: Option<VideoSourcePicker>,
    pub max_duration_ms: u64,
    pub max_width: u32,
    pub max_height: u32,
    pub max_fps: u32,
    pub max_bytes: u64,
}

/// Captured capability summary (screenshots/regions/windows + video caps + names).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaptureCapabilities {
    pub screenshots: bool,
    pub regions: bool,
    pub windows: bool,
    pub video: VideoCapabilities,
    pub backend: String,
    pub platform: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unavailable_reason: Option<String>,
}

/// Default bounded video caps: 120s, 1920x1080, 30 fps, 500 MiB.
#[must_use]
pub fn video_capabilities_unavailable() -> VideoCapabilities {
    VideoCapabilities {
        available: false,
        source_picker: None,
        max_duration_ms: 120_000,
        max_width: 1920,
        max_height: 1080,
        max_fps: 30,
        max_bytes: MAX_VIDEO_BYTES,
    }
}

/// Video start request; `consent` must be `true` (explicit user action).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VideoStartRequest {
    pub source_id: String,
    pub consent: bool,
    #[serde(default)]
    pub max_duration_ms: Option<u64>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub fps: Option<u32>,
}

/// Raw video result returned by a video backend.
#[derive(Debug, Clone, PartialEq)]
pub struct CapturedVideo {
    pub mime: String,
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub duration_ms: u64,
    pub fps: f64,
    pub frame_count: Option<u64>,
}

/// WebView-facing video result with media data URL.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaptureVideoResultView {
    pub mime: String,
    pub width: u32,
    pub height: u32,
    pub duration_ms: u64,
    pub fps: f64,
    pub frame_count: Option<u64>,
    pub size_bytes: u64,
    pub media_data_url: String,
}

impl CapturedVideo {
    /// Validates magic bytes/caps and converts to a WebView view.
    pub fn validate(&self, caps: &VideoCapabilities) -> CaptureResult<()> {
        if self.mime != "video/webm" && self.mime != "video/mp4" {
            return Err(CaptureCommandError::new(
                "invalid_capture",
                "Video must be WebM or MP4.",
            ));
        }
        if self.width == 0
            || self.height == 0
            || self.width > caps.max_width
            || self.height > caps.max_height
        {
            return Err(CaptureCommandError::new(
                "video_limit_exceeded",
                "Video dimensions exceed the allowed caps.",
            ));
        }
        if self.duration_ms == 0 || self.duration_ms > caps.max_duration_ms {
            return Err(CaptureCommandError::new(
                "video_duration_exceeded",
                "Video duration exceeds the allowed caps.",
            ));
        }
        if !self.fps.is_finite() || self.fps <= 0.0 || self.fps > f64::from(caps.max_fps) {
            return Err(CaptureCommandError::new(
                "video_limit_exceeded",
                "Video frame rate exceeds the allowed caps.",
            ));
        }
        if self.bytes.is_empty() || self.bytes.len() as u64 > caps.max_bytes {
            return Err(CaptureCommandError::new(
                "payload_too_large",
                "Video is empty or exceeds the recording size limit.",
            ));
        }
        let magic_ok = if self.mime == "video/webm" {
            self.bytes.starts_with(&[0x1a, 0x45, 0xdf, 0xa3])
        } else {
            self.bytes.len() >= 12 && &self.bytes[4..8] == b"ftyp"
        };
        if !magic_ok {
            return Err(CaptureCommandError::new(
                "invalid_capture",
                "Video bytes do not match the declared container.",
            ));
        }
        Ok(())
    }

    /// Converts a validated recording into the WebView view.
    pub fn to_view(&self, caps: &VideoCapabilities) -> CaptureResult<CaptureVideoResultView> {
        self.validate(caps)?;
        Ok(CaptureVideoResultView {
            mime: self.mime.clone(),
            width: self.width,
            height: self.height,
            duration_ms: self.duration_ms,
            fps: self.fps,
            frame_count: self.frame_count,
            size_bytes: self.bytes.len() as u64,
            media_data_url: data_url(&self.mime, &self.bytes),
        })
    }
}

/// Serializable video session status.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VideoStatusView {
    pub recording: bool,
    /// Native session identity, returned only to the window that started it.
    pub recording_id: Option<String>,
    pub started_at_ms: Option<u64>,
    pub max_duration_ms: u64,
    /// Native sharing time left at acknowledgement. A consumed first-frame
    /// wait never grants additional recording time to the client.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remaining_ms: Option<u64>,
}

/// Injectable screen/window capture backend.
pub trait CaptureBackend: Send + Sync {
    fn backend_name(&self) -> &str;
    fn platform(&self) -> &str;
    fn capabilities(&self) -> CaptureCapabilities;
    fn list_sources(&self) -> CaptureResult<Vec<CaptureSourceInfo>>;
    fn capture_snapshot(&self, request: &SnapshotRequest) -> CaptureResult<CapturedImage>;
    fn capture_thumbnail(&self, request: &ThumbnailRequest) -> CaptureResult<CapturedThumbnail>;
}

/// Native-only context tied to exactly one window and recording. A WebView
/// cannot supply a native window, replace the dispatcher, or revoke another
/// window's request. Destruction can signal an in-flight picker synchronously.
#[derive(Default)]
pub struct VideoOwner {
    pub(super) abandoned: Arc<AtomicBool>,
    #[cfg(all(windows, feature = "windows-recording"))]
    pub(super) picker: Option<super::windows_video::Dispatch>,
}

impl VideoOwner {
    pub fn lost(&self) -> bool {
        self.abandoned.load(std::sync::atomic::Ordering::Acquire)
    }
}

/// Injectable bounded video backend. The backend enforces the requested
/// duration even if its window stops responding. A successful stop or cancel
/// (or `video_not_recording`) confirms the backend released the device.
pub trait VideoBackend: Send + Sync {
    fn backend_name(&self) -> &str;
    fn capabilities(&self) -> VideoCapabilities;
    fn start(&self, request: &VideoStartRequest) -> CaptureResult<()>;
    fn start_owned(&self, request: &VideoStartRequest, owner: VideoOwner) -> CaptureResult<()> {
        if owner.lost() {
            return Err(CaptureCommandError::new(
                "capture_cancelled",
                "Capture window closed.",
            ));
        }
        self.start(request)
    }
    fn stop(&self) -> CaptureResult<CapturedVideo>;
    fn cancel(&self) -> CaptureResult<()>;
    /// Time left on the native sharing clock, sampled after source selection
    /// and first-frame startup. Backends without an independent timer omit it.
    fn remaining(&self) -> Option<std::time::Duration> {
        None
    }
    /// True only when a recorder stopped independently and its bounded
    /// result (or terminal error) can be collected by its owner.
    fn finished(&self) -> bool {
        false
    }
}

/// Production capture backend. Linux implementation lives in `capture::linux`.
pub struct SystemCaptureBackend;

#[cfg(windows)]
impl CaptureBackend for SystemCaptureBackend {
    fn backend_name(&self) -> &str {
        "windows-gdi"
    }

    fn platform(&self) -> &str {
        std::env::consts::OS
    }

    fn capabilities(&self) -> CaptureCapabilities {
        super::windows::capabilities()
    }

    fn list_sources(&self) -> CaptureResult<Vec<CaptureSourceInfo>> {
        super::windows::list_sources()
    }

    fn capture_snapshot(&self, request: &SnapshotRequest) -> CaptureResult<CapturedImage> {
        super::windows::capture_snapshot(request)
    }

    fn capture_thumbnail(&self, request: &ThumbnailRequest) -> CaptureResult<CapturedThumbnail> {
        super::windows::capture_thumbnail(request)
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
impl CaptureBackend for SystemCaptureBackend {
    fn backend_name(&self) -> &str {
        "unavailable"
    }

    fn platform(&self) -> &str {
        std::env::consts::OS
    }

    fn capabilities(&self) -> CaptureCapabilities {
        CaptureCapabilities {
            screenshots: false,
            regions: false,
            windows: false,
            video: video_capabilities_unavailable(),
            backend: "unavailable".to_string(),
            platform: std::env::consts::OS.to_string(),
            unavailable_reason: Some("capture_backend_unavailable".to_string()),
        }
    }

    fn list_sources(&self) -> CaptureResult<Vec<CaptureSourceInfo>> {
        Err(CaptureCommandError::new(
            "capture_backend_unavailable",
            "Screen capture is unavailable on this build.",
        ))
    }

    fn capture_snapshot(&self, request: &SnapshotRequest) -> CaptureResult<CapturedImage> {
        validate_snapshot_request(request)?;
        Err(CaptureCommandError::new(
            "capture_backend_unavailable",
            "Screen capture is unavailable on this build.",
        ))
    }

    fn capture_thumbnail(&self, request: &ThumbnailRequest) -> CaptureResult<CapturedThumbnail> {
        validate_thumbnail_request(request)?;
        Err(CaptureCommandError::new(
            "capture_backend_unavailable",
            "Screen capture is unavailable on this build.",
        ))
    }
}

/// Fail closed on platforms without a bounded recorder.
pub struct UnavailableVideoBackend;

impl VideoBackend for UnavailableVideoBackend {
    fn backend_name(&self) -> &str {
        "unavailable"
    }

    fn capabilities(&self) -> VideoCapabilities {
        video_capabilities_unavailable()
    }

    fn start(&self, _request: &VideoStartRequest) -> CaptureResult<()> {
        Err(CaptureCommandError::new(
            "video_capture_unavailable",
            "Video recording is unavailable on this build.",
        ))
    }

    fn stop(&self) -> CaptureResult<CapturedVideo> {
        Err(CaptureCommandError::new(
            "video_capture_unavailable",
            "Video recording is unavailable on this build.",
        ))
    }

    fn cancel(&self) -> CaptureResult<()> {
        Ok(())
    }
}
