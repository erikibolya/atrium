//! Process-local source IDs. Neither the device interface path nor native
//! window identifiers are part of the WebView/draft wire format.

use std::hash::{BuildHasher, Hash, RandomState};
use std::sync::LazyLock;

use super::{geometry, CaptureCommandError, CaptureResult, CaptureSourceInfo, PixelRect, RectF};

fn opaque_id(kind: &str, identity: impl Hash) -> String {
    // Wrappers instantiate a new backend for each request. Keep the two
    // independent hash seeds for the lifetime of this process only.
    static SEEDS: LazyLock<[RandomState; 2]> =
        LazyLock::new(|| [RandomState::new(), RandomState::new()]);
    let [a, b] = SEEDS.each_ref().map(|seed| seed.hash_one(&identity));
    format!("{kind}:{a:016x}{b:016x}")
}

pub(super) fn device_name(buffer: &[u16]) -> Option<&[u16]> {
    let end = buffer.iter().position(|&unit| unit == 0)?;
    (end > 0).then_some(&buffer[..end])
}

pub(super) fn screen_id(
    adapter: &[u16],
    interfaces: &mut [Vec<u16>],
    edges: [i32; 4],
    scale: f64,
) -> Option<String> {
    if adapter.is_empty() || interfaces.is_empty() || interfaces.iter().any(Vec::is_empty) {
        return None;
    }
    // A mirrored desktop can have several active monitor interfaces.
    interfaces.sort_unstable();
    Some(opaque_id(
        "screen",
        (adapter, interfaces, edges, scale.to_bits()),
    ))
}

pub(super) fn window_id(
    handle: usize,
    process: u32,
    thread: u32,
    class: &[u16],
    title: &str,
    edges: [i32; 4],
    scale: f64,
) -> Option<String> {
    if handle == 0 || process == 0 || thread == 0 || class.is_empty() {
        return None;
    }
    // HWNDs can be reused. These are observable properties, not a guarantee
    // against an identical replacement on the same thread.
    Some(opaque_id(
        "window",
        (
            handle,
            process,
            thread,
            class,
            title,
            edges,
            scale.to_bits(),
        ),
    ))
}

pub(super) fn unavailable() -> CaptureCommandError {
    CaptureCommandError::new("invalid_source", "Capture source is no longer available.")
}

// Rounding a subpixel region up to one pixel must never cross onto a
// neighbouring display, even if the normalized request was in bounds.
pub(super) fn validate_target(source: &CaptureSourceInfo, target: PixelRect) -> CaptureResult<()> {
    let bounds = geometry::logical_to_physical_rect(source.bounds, source.scale_factor)?;
    let pixels = RectF::new(
        target.x.into(),
        target.y.into(),
        target.width.into(),
        target.height.into(),
    );
    if !geometry::rect_contains(bounds, pixels) {
        return Err(CaptureCommandError::new(
            "invalid_region",
            "Region must be within the capture source.",
        ));
    }
    Ok(())
}

/// GDI reads are not atomic with enumeration. Discard the result if the
/// source disappeared or changed while the pixels were being copied.
pub(super) fn checked_read<T>(
    expected: &CaptureSourceInfo,
    mut current: impl FnMut() -> CaptureResult<Vec<CaptureSourceInfo>>,
    read: impl FnOnce() -> CaptureResult<T>,
) -> CaptureResult<T> {
    let mut verify = || {
        let sources = current()?;
        let mut matches = sources.iter().filter(|s| s.id == expected.id);
        let source = matches.next().ok_or_else(unavailable)?;
        if matches.next().is_some()
            || source.kind != expected.kind
            || source.bounds != expected.bounds
            || source.scale_factor != expected.scale_factor
            || (source.kind == "window" && source.title != expected.title)
        {
            return Err(unavailable());
        }
        Ok(())
    };
    verify()?;
    let pixels = read()?;
    verify()?;
    Ok(pixels)
}
