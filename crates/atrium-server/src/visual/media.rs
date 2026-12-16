//! Bounded capture upload configuration, streaming multipart reading, magic-byte MIME sniffing,
//! media header validation and trace scrubbing/parsing (P5-02).
//!
//! Caps default to the P5 limits (images 25 MiB, video 500 MiB, trace/JSON 5 MiB) and can be
//! overridden with `ATRIUM_VISUAL_*` environment variables. Tests may install an explicit
//! [`VisualConfig`] once per process through [`install_visual_config`].

use std::sync::OnceLock;

use atrium_contracts::capture::CaptureKind;
use atrium_contracts::capture::TraceDocument;
use atrium_contracts::validation::Validate;
use atrium_contracts::visual::CaptureUploadMetadata;
use atrium_core::redaction::RedactionConfig;
use atrium_core::visual::{ScrubbedTrace, TraceScrubError, VisualCaps, scrub_trace_value};
use axum::extract::Request;
use axum::extract::multipart::Field;
use axum::extract::{FromRequest, Multipart};
use serde_json::Value;

use crate::AppState;
use crate::api::http::{
    body_validation_failed, malformed_body_error, payload_too_large_error,
    unsupported_media_type_error,
};
use crate::artifacts::detect_mime;
use crate::error::{ApiError, ApiResult, ErrorCode};

/// Environment variable overriding maximum metadata JSON bytes.
pub const VISUAL_MAX_METADATA_BYTES_ENV: &str = "ATRIUM_VISUAL_MAX_METADATA_BYTES";
/// Environment variable overriding maximum image bytes.
pub const VISUAL_MAX_IMAGE_BYTES_ENV: &str = "ATRIUM_VISUAL_MAX_IMAGE_BYTES";
/// Environment variable overriding maximum video bytes.
pub const VISUAL_MAX_VIDEO_BYTES_ENV: &str = "ATRIUM_VISUAL_MAX_VIDEO_BYTES";
/// Environment variable overriding maximum trace JSON bytes.
pub const VISUAL_MAX_TRACE_BYTES_ENV: &str = "ATRIUM_VISUAL_MAX_TRACE_BYTES";
/// Environment variable overriding maximum image/video dimensions.
pub const VISUAL_MAX_DIMENSION_ENV: &str = "ATRIUM_VISUAL_MAX_DIMENSION";
/// Environment variable overriding maximum decoded image pixels.
pub const VISUAL_MAX_PIXELS_ENV: &str = "ATRIUM_VISUAL_MAX_PIXELS";
/// Environment variable overriding maximum video duration milliseconds.
pub const VISUAL_MAX_DURATION_MS_ENV: &str = "ATRIUM_VISUAL_MAX_DURATION_MS";
/// Environment variable overriding maximum video frame rate.
pub const VISUAL_MAX_FPS_ENV: &str = "ATRIUM_VISUAL_MAX_FPS";
/// Environment variable overriding maximum video frame count.
pub const VISUAL_MAX_FRAME_COUNT_ENV: &str = "ATRIUM_VISUAL_MAX_FRAME_COUNT";
/// Environment variable overriding maximum annotations per capture.
pub const VISUAL_MAX_ANNOTATIONS_ENV: &str = "ATRIUM_VISUAL_MAX_ANNOTATIONS";
/// Environment variable overriding maximum upload requests per account/window.
pub const VISUAL_MAX_UPLOADS_PER_WINDOW_ENV: &str = "ATRIUM_VISUAL_MAX_UPLOADS_PER_WINDOW";
/// Environment variable overriding the upload rate-limit window in seconds.
pub const VISUAL_UPLOAD_WINDOW_SECS_ENV: &str = "ATRIUM_VISUAL_UPLOAD_WINDOW_SECS";

/// Media MIME types allowed for screenshot/trace image media.
pub const ALLOWED_IMAGE_MIMES: &[&str] = &["image/png", "image/jpeg", "image/webp"];
/// Media MIME types allowed for video capture media.
pub const ALLOWED_VIDEO_MIMES: &[&str] = &["video/mp4", "video/webm"];
/// MIME types allowed for trace artifacts.
pub const ALLOWED_TRACE_MIMES: &[&str] = &["application/json"];

/// Visual upload/decoder/prompt caps loaded from configuration.
#[derive(Debug, Clone)]
pub struct VisualConfig {
    /// Pure caps used for validation and bounded processing.
    pub caps: VisualCaps,
    /// Allowlisted image MIME types.
    pub allowed_image_mimes: Vec<String>,
    /// Allowlisted video MIME types.
    pub allowed_video_mimes: Vec<String>,
    /// Allowlisted trace MIME types.
    pub allowed_trace_mimes: Vec<String>,
}

impl Default for VisualConfig {
    fn default() -> Self {
        Self {
            caps: VisualCaps::default(),
            allowed_image_mimes: ALLOWED_IMAGE_MIMES
                .iter()
                .map(|m| (*m).to_owned())
                .collect(),
            allowed_video_mimes: ALLOWED_VIDEO_MIMES
                .iter()
                .map(|m| (*m).to_owned())
                .collect(),
            allowed_trace_mimes: ALLOWED_TRACE_MIMES
                .iter()
                .map(|m| (*m).to_owned())
                .collect(),
        }
    }
}

impl VisualConfig {
    /// Loads configuration from environment variables with safe defaults.
    #[must_use]
    pub fn from_env() -> Self {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// Loads configuration from a lookup function (testable, pure).
    #[must_use]
    pub fn from_lookup<F>(lookup: F) -> Self
    where
        F: Fn(&str) -> Option<String>,
    {
        let defaults = VisualCaps::default();
        let parse_u64 = |name: &str, default: u64| -> u64 {
            lookup(name)
                .and_then(|value| value.trim().parse::<u64>().ok())
                .filter(|value| *value > 0)
                .unwrap_or(default)
        };
        let parse_u32 = |name: &str, default: u32| -> u32 {
            lookup(name)
                .and_then(|value| value.trim().parse::<u32>().ok())
                .filter(|value| *value > 0)
                .unwrap_or(default)
        };
        let parse_usize = |name: &str, default: usize| -> usize {
            lookup(name)
                .and_then(|value| value.trim().parse::<usize>().ok())
                .filter(|value| *value > 0)
                .unwrap_or(default)
        };
        let max_fps = lookup(VISUAL_MAX_FPS_ENV)
            .and_then(|value| value.trim().parse::<f64>().ok())
            .filter(|value| value.is_finite() && *value > 0.0)
            .unwrap_or(defaults.max_fps);
        let caps = VisualCaps {
            max_metadata_bytes: parse_u64(
                VISUAL_MAX_METADATA_BYTES_ENV,
                defaults.max_metadata_bytes,
            ),
            max_image_bytes: parse_u64(VISUAL_MAX_IMAGE_BYTES_ENV, defaults.max_image_bytes),
            max_video_bytes: parse_u64(VISUAL_MAX_VIDEO_BYTES_ENV, defaults.max_video_bytes),
            max_trace_bytes: parse_u64(VISUAL_MAX_TRACE_BYTES_ENV, defaults.max_trace_bytes),
            max_dimension: parse_u32(VISUAL_MAX_DIMENSION_ENV, defaults.max_dimension),
            max_pixels: parse_u64(VISUAL_MAX_PIXELS_ENV, defaults.max_pixels),
            max_duration_ms: parse_u64(VISUAL_MAX_DURATION_MS_ENV, defaults.max_duration_ms),
            max_fps,
            max_frame_count: parse_u64(VISUAL_MAX_FRAME_COUNT_ENV, defaults.max_frame_count),
            max_annotations: parse_usize(VISUAL_MAX_ANNOTATIONS_ENV, defaults.max_annotations),
            max_text_chars: defaults.max_text_chars,
            max_freehand_points: defaults.max_freehand_points,
            max_trace_entries: defaults.max_trace_entries,
            max_trace_string_chars: defaults.max_trace_string_chars,
            max_context_bytes: defaults.max_context_bytes,
            max_uploads_per_window: parse_usize(
                VISUAL_MAX_UPLOADS_PER_WINDOW_ENV,
                defaults.max_uploads_per_window,
            ),
            upload_window_secs: parse_u64(
                VISUAL_UPLOAD_WINDOW_SECS_ENV,
                defaults.upload_window_secs,
            ),
        };
        Self {
            caps,
            allowed_image_mimes: ALLOWED_IMAGE_MIMES
                .iter()
                .map(|m| (*m).to_owned())
                .collect(),
            allowed_video_mimes: ALLOWED_VIDEO_MIMES
                .iter()
                .map(|m| (*m).to_owned())
                .collect(),
            allowed_trace_mimes: ALLOWED_TRACE_MIMES
                .iter()
                .map(|m| (*m).to_owned())
                .collect(),
        }
    }

    /// Returns the maximum media bytes for a capture kind.
    #[must_use]
    pub fn max_media_bytes(&self, kind: CaptureKind) -> u64 {
        match kind {
            CaptureKind::Video => self.caps.max_video_bytes,
            CaptureKind::Screenshot | CaptureKind::Trace => self.caps.max_image_bytes,
        }
    }

    /// Builds the init/limits response for a capture kind.
    #[must_use]
    pub fn upload_init_response(
        &self,
        kind: CaptureKind,
    ) -> atrium_contracts::visual::UploadInitResponse {
        atrium_contracts::visual::UploadInitResponse {
            max_metadata_bytes: self.caps.max_metadata_bytes,
            max_image_bytes: self.caps.max_image_bytes,
            max_video_bytes: self.caps.max_video_bytes,
            max_trace_bytes: self.caps.max_trace_bytes,
            max_media_bytes_for_kind: self.max_media_bytes(kind),
            max_dimension: self.caps.max_dimension,
            max_pixels: self.caps.max_pixels,
            max_duration_ms: self.caps.max_duration_ms,
            max_fps: self.caps.max_fps,
            max_frame_count: self.caps.max_frame_count,
            max_annotations: u32::try_from(self.caps.max_annotations).unwrap_or(u32::MAX),
            max_text_chars: u32::try_from(self.caps.max_text_chars).unwrap_or(u32::MAX),
            max_trace_entries: u32::try_from(self.caps.max_trace_entries).unwrap_or(u32::MAX),
            allowed_media_mimes: match kind {
                CaptureKind::Video => self.allowed_video_mimes.clone(),
                CaptureKind::Screenshot | CaptureKind::Trace => self.allowed_image_mimes.clone(),
            },
            allowed_trace_mimes: self.allowed_trace_mimes.clone(),
            metadata_part: "metadata".to_owned(),
            media_part: "media".to_owned(),
            trace_part: "trace".to_owned(),
        }
    }
}

static VISUAL_CONFIG: OnceLock<VisualConfig> = OnceLock::new();

/// Installs the process-wide visual configuration once (used by server composition/tests).
///
/// Returns `false` when a configuration was already installed (the first install wins).
pub fn install_visual_config(config: VisualConfig) -> bool {
    VISUAL_CONFIG.set(config).is_ok()
}

/// Returns the active visual configuration, loading environment defaults on first use.
#[must_use]
pub fn visual_config() -> &'static VisualConfig {
    VISUAL_CONFIG.get_or_init(VisualConfig::from_env)
}

fn multipart_error() -> ApiError {
    ApiError::new(ErrorCode::MalformedRequest, "Malformed multipart request.")
}

fn validation_issue(path: &str, code: &str, message: &str) -> ApiError {
    body_validation_failed(vec![atrium_contracts::validation::ValidationIssue::body(
        path, code, message,
    )])
}

/// Bounded upload parts read from the multipart request.
pub struct ParsedCaptureUpload {
    /// Parsed strict metadata JSON part.
    pub metadata: CaptureUploadMetadata,
    /// Media file bytes (if provided).
    pub media: Option<Vec<u8>>,
    /// Trace JSON bytes (if provided).
    pub trace: Option<Vec<u8>>,
}

async fn read_bounded_field(mut field: Field<'_>, max_bytes: u64) -> ApiResult<Vec<u8>> {
    let mut data = Vec::new();
    while let Some(chunk) = field.chunk().await.map_err(|_| multipart_error())? {
        let next_len = data.len().saturating_add(chunk.len());
        if u64::try_from(next_len).unwrap_or(u64::MAX) > max_bytes {
            return Err(payload_too_large_error(max_bytes));
        }
        data.extend_from_slice(&chunk);
    }
    Ok(data)
}

/// Reads the bounded multipart capture upload (`metadata` JSON part + optional `media`/`trace`
/// parts) while enforcing per-kind caps during streaming.
///
/// The metadata part must be present. If `media` precedes `metadata`, the upper bound of the
/// image/video caps applies while streaming and the kind-specific cap is rechecked once metadata
/// arrives; clients should send `metadata` first (the documented order).
///
/// # Errors
///
/// Returns `413 payload_too_large` while streaming when a cap is exceeded, `415` for wrong
/// content type, `400` for malformed multipart/metadata JSON and `422` for missing required parts.
#[allow(clippy::too_many_lines)]
pub async fn read_capture_multipart(
    state: &AppState,
    request: Request,
    config: &VisualConfig,
) -> ApiResult<ParsedCaptureUpload> {
    let content_type = request
        .headers()
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !content_type.starts_with("multipart/form-data") {
        return Err(unsupported_media_type_error());
    }
    let mut multipart = Multipart::from_request(request, state)
        .await
        .map_err(|_| multipart_error())?;
    let mut metadata: Option<CaptureUploadMetadata> = None;
    let mut media: Option<Vec<u8>> = None;
    let mut trace: Option<Vec<u8>> = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| multipart_error())?
    {
        let Some(name) = field.name().map(str::to_owned) else {
            return Err(multipart_error());
        };
        match name.as_str() {
            "metadata" => {
                if metadata.is_some() {
                    return Err(validation_issue(
                        "/metadata",
                        "duplicate",
                        "Only one metadata part is allowed.",
                    ));
                }
                let bytes = read_bounded_field(field, config.caps.max_metadata_bytes).await?;
                let parsed: CaptureUploadMetadata =
                    serde_json::from_slice(&bytes).map_err(|_| malformed_body_error())?;
                metadata = Some(parsed);
            }
            "media" => {
                if media.is_some() {
                    return Err(validation_issue(
                        "/media",
                        "duplicate",
                        "Only one media part is allowed.",
                    ));
                }
                let cap = metadata.as_ref().map_or_else(
                    || config.caps.max_image_bytes.max(config.caps.max_video_bytes),
                    |meta| config.max_media_bytes(meta.kind),
                );
                let bytes = read_bounded_field(field, cap).await?;
                if let Some(meta) = metadata.as_ref() {
                    let kind_cap = config.max_media_bytes(meta.kind);
                    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > kind_cap {
                        return Err(payload_too_large_error(kind_cap));
                    }
                }
                media = Some(bytes);
            }
            "trace" => {
                if trace.is_some() {
                    return Err(validation_issue(
                        "/trace",
                        "duplicate",
                        "Only one trace part is allowed.",
                    ));
                }
                let bytes = read_bounded_field(field, config.caps.max_trace_bytes).await?;
                trace = Some(bytes);
            }
            other => {
                return Err(validation_issue(
                    &format!("/{other}"),
                    "unknown_field",
                    "Unknown multipart form field.",
                ));
            }
        }
    }
    let Some(metadata) = metadata else {
        return Err(validation_issue(
            "/metadata",
            "required",
            "A metadata JSON part is required.",
        ));
    };
    if let Some(bytes) = &media {
        let kind_cap = config.max_media_bytes(metadata.kind);
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > kind_cap {
            return Err(payload_too_large_error(kind_cap));
        }
    }
    match metadata.kind {
        CaptureKind::Screenshot | CaptureKind::Video => {
            if media.is_none() {
                return Err(validation_issue(
                    "/media",
                    "required",
                    "A media file part is required.",
                ));
            }
        }
        CaptureKind::Trace => {
            if trace.is_none() {
                return Err(validation_issue(
                    "/trace",
                    "required",
                    "A trace JSON part is required for trace captures.",
                ));
            }
        }
    }
    if trace.is_some() && metadata.kind != CaptureKind::Trace && media.is_none() {
        return Err(validation_issue(
            "/media",
            "required",
            "A media file part is required.",
        ));
    }
    Ok(ParsedCaptureUpload {
        metadata,
        media,
        trace,
    })
}

/// Sniffed media metadata verified from bytes (never trusts client Content-Type/filename).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedMedia {
    /// Sniffed lowercase MIME type.
    pub mime: String,
    /// Detected natural width (header-derived for images; metadata-verified for video).
    pub width: u32,
    /// Detected natural height.
    pub height: u32,
}

/// Sniffs and validates media bytes for a capture kind against the allowlist and dimension caps.
///
/// # Errors
///
/// Returns `415 unsupported_media_type` for disallowed/malformed magic/header, `413` when the
/// media exceeds the configured kind cap and `422 validation_failed` when declared dimensions do
/// not match the image header or exceed configured caps.
pub fn detect_and_validate_media(
    kind: CaptureKind,
    declared_width: u32,
    declared_height: u32,
    bytes: &[u8],
    config: &VisualConfig,
) -> ApiResult<DetectedMedia> {
    let cap = match kind {
        CaptureKind::Video => config.caps.max_video_bytes,
        CaptureKind::Screenshot | CaptureKind::Trace => config.caps.max_image_bytes,
    };
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > cap {
        return Err(payload_too_large_error(cap));
    }
    let Some(mime) = detect_mime(bytes) else {
        return Err(unsupported_media_type_error());
    };
    let allowed = match kind {
        CaptureKind::Video => config.allowed_video_mimes.as_slice(),
        CaptureKind::Screenshot | CaptureKind::Trace => config.allowed_image_mimes.as_slice(),
    };
    if !allowed.iter().any(|item| item == mime) {
        return Err(unsupported_media_type_error());
    }
    let (width, height) = match mime {
        "image/png" => parse_png_dimensions(bytes).ok_or_else(|| {
            ApiError::new(ErrorCode::UnsupportedMediaType, "Image media is malformed.")
        })?,
        "image/jpeg" => parse_jpeg_dimensions(bytes).ok_or_else(|| {
            ApiError::new(ErrorCode::UnsupportedMediaType, "Image media is malformed.")
        })?,
        "image/webp" => parse_webp_dimensions(bytes).ok_or_else(|| {
            ApiError::new(ErrorCode::UnsupportedMediaType, "Image media is malformed.")
        })?,
        "video/mp4" => {
            if bytes.len() < 12 || &bytes[4..8] != b"ftyp" {
                return Err(ApiError::new(
                    ErrorCode::UnsupportedMediaType,
                    "Video media is malformed.",
                ));
            }
            (declared_width, declared_height)
        }
        "video/webm" => {
            if bytes.len() < 8 || !bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
                return Err(ApiError::new(
                    ErrorCode::UnsupportedMediaType,
                    "Video media is malformed.",
                ));
            }
            (declared_width, declared_height)
        }
        _ => return Err(unsupported_media_type_error()),
    };
    if width != declared_width || height != declared_height {
        let mut issues = Vec::new();
        if width != declared_width {
            issues.push(atrium_contracts::validation::ValidationIssue::body(
                "/media/width",
                "invalid_value",
                "Declared width must match the media header.",
            ));
        }
        if height != declared_height {
            issues.push(atrium_contracts::validation::ValidationIssue::body(
                "/media/height",
                "invalid_value",
                "Declared height must match the media header.",
            ));
        }
        return Err(body_validation_failed(issues));
    }
    if width == 0
        || height == 0
        || width > config.caps.max_dimension
        || height > config.caps.max_dimension
    {
        return Err(validation_issue(
            "/media",
            "out_of_range",
            "Media dimensions exceed the configured cap.",
        ));
    }
    let pixels = u64::from(width) * u64::from(height);
    if pixels > config.caps.max_pixels {
        return Err(validation_issue(
            "/media",
            "out_of_range",
            "Image dimensions exceed the configured pixel cap.",
        ));
    }
    Ok(DetectedMedia {
        mime: mime.to_owned(),
        width,
        height,
    })
}

fn parse_png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    const PNG_SIG: &[u8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 24 || !bytes.starts_with(PNG_SIG) {
        return None;
    }
    let chunk_len = u32::from_be_bytes(bytes[8..12].try_into().ok()?);
    if chunk_len != 13 || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let height = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    if width == 0 || height == 0 {
        return None;
    }
    Some((width, height))
}

fn parse_jpeg_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 || bytes[2] != 0xFF {
        return None;
    }
    let mut index = 2usize;
    while index + 1 < bytes.len() {
        if bytes[index] != 0xFF {
            index += 1;
            continue;
        }
        while index < bytes.len() && bytes[index] == 0xFF {
            index += 1;
        }
        let marker = *bytes.get(index)?;
        index += 1;
        if marker == 0xD9 || marker == 0xDA {
            break;
        }
        if marker == 0x01 || (0xD0..=0xD7).contains(&marker) {
            continue;
        }
        if index + 2 > bytes.len() {
            return None;
        }
        let length = usize::from(u16::from_be_bytes([bytes[index], bytes[index + 1]]));
        if length < 2 || index + length > bytes.len() {
            return None;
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
                return None;
            }
            let height = u32::from(u16::from_be_bytes([bytes[index + 3], bytes[index + 4]]));
            let width = u32::from(u16::from_be_bytes([bytes[index + 5], bytes[index + 6]]));
            if width == 0 || height == 0 {
                return None;
            }
            return Some((width, height));
        }
        index += length;
    }
    None
}

fn parse_webp_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 30 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
        return None;
    }
    match &bytes[12..16] {
        b"VP8X" => {
            let width = 1 + u32::from_le_bytes([bytes[24], bytes[25], bytes[26], 0]);
            let height = 1 + u32::from_le_bytes([bytes[27], bytes[28], bytes[29], 0]);
            if width == 0 || height == 0 {
                None
            } else {
                Some((width, height))
            }
        }
        b"VP8 " => {
            if bytes.len() < 30 || &bytes[23..26] != b"\x9d\x01\x2a" {
                return None;
            }
            let width = u32::from(u16::from_le_bytes([bytes[26], bytes[27]]) & 0x3FFF);
            let height = u32::from(u16::from_le_bytes([bytes[28], bytes[29]]) & 0x3FFF);
            if width == 0 || height == 0 {
                None
            } else {
                Some((width, height))
            }
        }
        b"VP8L" => {
            if bytes.len() < 25 || bytes[20] != 0x2F {
                return None;
            }
            let bits = u32::from_le_bytes([bytes[21], bytes[22], bytes[23], bytes[24]]);
            let width = 1 + (bits & 0x3FFF);
            let height = 1 + ((bits >> 14) & 0x3FFF);
            if width == 0 || height == 0 {
                None
            } else {
                Some((width, height))
            }
        }
        _ => None,
    }
}

/// Parsed/validated scrubbed trace document ready for storage.
#[derive(Debug, Clone)]
pub struct ScrubbedTraceDocument {
    /// Canonical scrubbed trace JSON bytes (headers/cookies/query tokens/keystrokes removed).
    pub canonical_bytes: Vec<u8>,
    /// Parsed strict trace document.
    pub document: TraceDocument,
    /// Scrubbed summary metadata.
    pub summary: atrium_core::visual::TraceSummary,
}

/// Scrubs and strictly validates trace JSON bytes.
///
/// # Errors
///
/// Returns `415`/`422` for malformed/unsupported trace JSON and `413` when scrubbed or raw trace
/// exceeds configured caps.
pub fn parse_and_scrub_trace(
    bytes: &[u8],
    caps: &VisualCaps,
    redaction: &RedactionConfig,
) -> ApiResult<ScrubbedTraceDocument> {
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > caps.max_trace_bytes {
        return Err(payload_too_large_error(caps.max_trace_bytes));
    }
    let raw: Value = serde_json::from_slice(bytes)
        .map_err(|_| validation_issue("/trace", "invalid_format", "Trace must be valid JSON."))?;
    let scrubbed: ScrubbedTrace =
        scrub_trace_value(&raw, caps, redaction).map_err(|error| match error {
            TraceScrubError::TooLarge => payload_too_large_error(caps.max_trace_bytes),
            TraceScrubError::UnsupportedVersion => validation_issue(
                "/trace/version",
                "invalid_enum",
                "Unsupported trace version.",
            ),
            TraceScrubError::MalformedTrace => {
                validation_issue("/trace", "invalid_format", "Trace document is malformed.")
            }
        })?;
    let document: TraceDocument = serde_json::from_value(scrubbed.value.clone()).map_err(|_| {
        validation_issue(
            "/trace",
            "invalid_format",
            "Trace document does not match trace v1.",
        )
    })?;
    document.validate().map_err(body_validation_failed)?;
    let canonical_bytes = serde_json::to_vec(
        &serde_json::to_value(&document).map_err(|_| ApiError::internal_error())?,
    )
    .map_err(|_| ApiError::internal_error())?;
    if u64::try_from(canonical_bytes.len()).unwrap_or(u64::MAX) > caps.max_trace_bytes {
        return Err(payload_too_large_error(caps.max_trace_bytes));
    }
    Ok(ScrubbedTraceDocument {
        canonical_bytes,
        document,
        summary: scrubbed.summary,
    })
}
