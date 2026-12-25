//! Shared bounded limits for desktop capture drafts and uploads (mirror server defaults).

/// Maximum screenshot media bytes (25 MiB).
pub const MAX_IMAGE_BYTES: u64 = 25 * 1024 * 1024;
/// Maximum live source thumbnail width in pixels.
pub const MAX_THUMBNAIL_WIDTH: u32 = 480;
/// Maximum live source thumbnail height in pixels.
pub const MAX_THUMBNAIL_HEIGHT: u32 = 270;
/// Maximum encoded live source thumbnail PNG bytes (512 KiB).
pub const MAX_THUMBNAIL_BYTES: u64 = 512 * 1024;
/// Maximum video media bytes (500 MiB).
pub const MAX_VIDEO_BYTES: u64 = 500 * 1024 * 1024;
/// Maximum trace JSON bytes (5 MiB).
pub const MAX_TRACE_BYTES: u64 = 5 * 1024 * 1024;
/// Maximum metadata JSON multipart part bytes (2 MiB).
pub const MAX_METADATA_PART_BYTES: usize = 2 * 1024 * 1024;
/// Maximum annotations per capture.
pub const MAX_DRAFT_ANNOTATIONS: usize = 200;
/// Maximum stored draft.json metadata bytes.
pub const MAX_DRAFT_METADATA_BYTES: usize = 2 * 1024 * 1024;
/// Maximum drafts kept in the local store (quota; save fails instead of silent deletion).
pub const MAX_DRAFTS: usize = 50;
/// Maximum idempotency key characters.
pub const MAX_IDEMPOTENCY_KEY_LEN: usize = 200;
/// Maximum forwarded API response bytes.
pub const MAX_CAPTURE_RESPONSE_BYTES: usize = 8 * 1024 * 1024;
/// Maximum intake JSON request body bytes.
pub const MAX_INTAKE_BODY_BYTES: usize = 256 * 1024;
