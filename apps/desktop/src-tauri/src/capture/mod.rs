//! Atrium Capture desktop engine (P5-05).
//!
//! Native capture engine with injectable backends for tests:
//! - `geometry`: multi-monitor / DPI / normalized-region coordinate math.
//! - `image`: bounded BGRA/RGBA conversion, cropping and PNG encoding for native capture.
//! - `plan`: pure snapshot -> bounded physical pixel plan resolution.
//! - `windows` (cfg(windows)): GDI screen/region/window capture and Win32 global hotkeys.
//! - `windows_video`: opt-in system picker, Windows Graphics Capture and silent H.264 MP4.
//! - `linux`: portal-authorized PipeWire frames, cropped PNGs and bounded WebM recordings.
//! - `media`: source/snapshot/video types, validation, `CaptureBackend` / `VideoBackend` traits,
//!   and production `SystemCaptureBackend`.
//! - `hotkey`: accelerator validation and conflict-safe registration manager (Windows backend,
//!   fail-closed elsewhere).
//! - `drafts`: user-scoped app-data draft store with redaction, path containment, bounded files
//!   and persistence of offline queue state.
//! - `upload`: authenticated multipart capture upload and intake JSON (create task / attach)
//!   using the P6-01 keyring credential and authenticated transport.
//! - `state` / `commands`: application state and Tauri command wrappers.
//!
//! Unsupported platforms report unavailable capabilities. Tokens never enter
//! WebView payloads, drafts, offline exports or command errors. No raw shell commands or host
//! configuration writes exist in this module.

pub mod base64;
pub mod commands;
pub mod drafts;
pub mod error;
pub mod geometry;
pub mod hotkey;
pub mod image;
pub mod limits;
#[cfg(target_os = "linux")]
mod linux;
pub mod media;
pub mod plan;
pub mod redaction;
pub mod state;
pub mod upload;
#[cfg(windows)]
pub mod windows;
#[cfg(all(windows, feature = "windows-recording"))]
mod windows_video;

pub use error::{CaptureCommandError, CaptureResult};
pub use state::CaptureState;

/// Current Unix time in milliseconds (saturating on pre-epoch clocks).
#[must_use]
pub fn unix_ms_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| u64::try_from(duration.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

/// Formats Unix milliseconds as an RFC 3339 UTC timestamp with millisecond precision.
#[must_use]
pub fn format_unix_ms_rfc3339(ms: u64) -> String {
    let total_seconds = ms / 1000;
    let millis = ms % 1000;
    let days = (total_seconds / 86_400) as i64;
    let second_of_day = total_seconds % 86_400;
    let hour = second_of_day / 3600;
    let minute = (second_of_day % 3600) / 60;
    let second = second_of_day % 60;

    // Howard Hinnant's civil-from-days algorithm (UTC).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}
