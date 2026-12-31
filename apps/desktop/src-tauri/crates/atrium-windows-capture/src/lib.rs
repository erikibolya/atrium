//! Windows recording for Atrium Capture. All native failures cross the API
//! boundary as classifications, without OS strings, source titles or paths.

#![deny(unsafe_op_in_unsafe_fn)]

pub const MAX_WIDTH: u32 = 1920;
pub const MAX_HEIGHT: u32 = 1080;
pub const MAX_FPS: u32 = 30;
pub const MAX_DURATION_MS: u64 = 120_000;
pub const MAX_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_SOURCE_EDGE: u32 = 8192;
pub const MAX_SOURCE_PIXELS: u64 = 4096 * 2160;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidSettings,
    Unavailable,
    Cancelled,
    SourceLost,
    TooLarge,
    Failed,
    Timeout,
    Busy,
    InsecureStorage,
}

#[cfg(windows)]
mod encoder;
mod frames;
#[cfg(windows)]
mod picker;
#[cfg(all(test, not(windows)))]
#[path = "picker/lifecycle.rs"]
mod picker_lifecycle;
#[cfg(any(windows, test))]
mod pixels;
#[cfg(windows)]
pub mod privacy;
#[cfg(any(windows, test))]
mod record;
#[cfg(any(windows, test))]
mod session;
mod stream;

#[cfg(windows)]
pub use picker::PickerRequest;
#[cfg(windows)]
pub use session::Recorder;

/// Values come from the consented request. A GDI identifier, title or HWND
/// is never accepted as authorization to choose a video source.
#[derive(Debug, PartialEq, Eq)]
pub struct Settings {
    size: (u32, u32),
    fps: u32,
    duration_ms: u64,
}

impl Settings {
    pub fn new(
        source_id: &str,
        consent: bool,
        size: (u32, u32),
        fps: u32,
        duration_ms: u64,
    ) -> Result<Self, Error> {
        if !consent {
            return Err(Error::Cancelled);
        }
        if source_id != "windows:picker"
            || !(2..=MAX_WIDTH).contains(&size.0)
            || !(2..=MAX_HEIGHT).contains(&size.1)
            || !(1..=MAX_FPS).contains(&fps)
            || duration_ms > MAX_DURATION_MS
            || duration_ms * u64::from(fps) < 1000
        {
            return Err(Error::InvalidSettings);
        }
        Ok(Self {
            size,
            fps,
            duration_ms,
        })
    }
}

/// No source identifier, title, raw OS diagnostics, or audio.
pub struct Clip {
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub duration_ms: u64,
    pub fps: u32,
    pub frame_count: u64,
}
