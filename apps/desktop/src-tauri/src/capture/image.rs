//! Bounded raw-bitmap validation and PNG encoding for native capture backends.
//!
//! Windows GDI returns 32-bit BGRA DIB buffers (top-down). These pure helpers validate buffer
//! sizes/limits, convert to RGBA and encode a PNG using the same `png` crate version already
//! present transitively through Tauri. Errors are static and value-free.

use super::error::{CaptureCommandError, CaptureResult};
use super::limits::{
    MAX_IMAGE_BYTES, MAX_THUMBNAIL_BYTES, MAX_THUMBNAIL_HEIGHT, MAX_THUMBNAIL_WIDTH,
};

/// Maximum accepted capture width in pixels.
pub const MAX_CAPTURE_WIDTH: u32 = 16_384;
/// Maximum accepted capture height in pixels.
pub const MAX_CAPTURE_HEIGHT: u32 = 16_384;
/// Maximum accepted raw capture pixel count (covers 8K 7680x4320 with DPI scaling headroom).
pub const MAX_CAPTURE_PIXELS: u64 = 33_554_432;

/// Validates positive, bounded capture dimensions.
pub fn validate_dimensions(width: u32, height: u32) -> CaptureResult<()> {
    if width == 0 || height == 0 {
        return Err(CaptureCommandError::new(
            "invalid_capture",
            "Capture dimensions must be positive.",
        ));
    }
    let pixels = u64::from(width) * u64::from(height);
    if width > MAX_CAPTURE_WIDTH || height > MAX_CAPTURE_HEIGHT || pixels > MAX_CAPTURE_PIXELS {
        return Err(CaptureCommandError::new(
            "capture_too_large",
            "Capture dimensions exceed the allowed limit.",
        ));
    }
    Ok(())
}

fn expected_bgra_len(width: u32, height: u32) -> CaptureResult<usize> {
    validate_dimensions(width, height)?;
    let bytes = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| {
            CaptureCommandError::new(
                "capture_too_large",
                "Capture dimensions exceed the allowed limit.",
            )
        })?;
    usize::try_from(bytes).map_err(|_| {
        CaptureCommandError::new(
            "capture_too_large",
            "Capture dimensions exceed the allowed limit.",
        )
    })
}

/// Converts a tightly packed top-down 32-bit BGRA buffer to RGBA (alpha forced opaque).
pub fn bgra_to_rgba(width: u32, height: u32, bgra: &[u8]) -> CaptureResult<Vec<u8>> {
    let expected = expected_bgra_len(width, height)?;
    if bgra.len() != expected {
        return Err(CaptureCommandError::new(
            "capture_failed",
            "Capture buffer size is invalid.",
        ));
    }
    let mut rgba = Vec::with_capacity(expected);
    for pixel in bgra.chunks_exact(4) {
        rgba.push(pixel[2]);
        rgba.push(pixel[1]);
        rgba.push(pixel[0]);
        rgba.push(0xff);
    }
    Ok(rgba)
}

/// Crops a tightly packed top-down 32-bit BGRA bitmap to `(x, y, crop_width, crop_height)`.
pub fn crop_bgra(
    width: u32,
    height: u32,
    bgra: &[u8],
    x: u32,
    y: u32,
    crop_width: u32,
    crop_height: u32,
) -> CaptureResult<Vec<u8>> {
    let expected = expected_bgra_len(width, height)?;
    if bgra.len() != expected {
        return Err(CaptureCommandError::new(
            "capture_failed",
            "Capture buffer size is invalid.",
        ));
    }
    validate_dimensions(crop_width, crop_height)?;
    let end_x = u64::from(x) + u64::from(crop_width);
    let end_y = u64::from(y) + u64::from(crop_height);
    if end_x > u64::from(width) || end_y > u64::from(height) {
        return Err(CaptureCommandError::new(
            "capture_failed",
            "Capture crop is out of bounds.",
        ));
    }
    let stride = usize::try_from(width)
        .ok()
        .and_then(|value| value.checked_mul(4))
        .ok_or_else(|| {
            CaptureCommandError::new(
                "capture_too_large",
                "Capture dimensions exceed the allowed limit.",
            )
        })?;
    let row_bytes = usize::try_from(crop_width)
        .ok()
        .and_then(|value| value.checked_mul(4))
        .ok_or_else(|| {
            CaptureCommandError::new(
                "capture_too_large",
                "Capture dimensions exceed the allowed limit.",
            )
        })?;
    let mut out = Vec::with_capacity(row_bytes.saturating_mul(crop_height as usize));
    for row in 0..crop_height {
        let start =
            (usize::try_from(y + row).unwrap_or(0) * stride) + usize::try_from(x).unwrap_or(0) * 4;
        out.extend_from_slice(&bgra[start..start + row_bytes]);
    }
    Ok(out)
}

/// Encodes tightly packed RGBA pixels as a PNG, enforcing the 25 MiB screenshot cap.
pub fn encode_png_rgba(width: u32, height: u32, rgba: &[u8]) -> CaptureResult<Vec<u8>> {
    let expected = expected_bgra_len(width, height)?;
    if rgba.len() != expected {
        return Err(CaptureCommandError::new(
            "capture_failed",
            "Capture buffer size is invalid.",
        ));
    }
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|_| {
            CaptureCommandError::new("capture_failed", "Screenshot could not be encoded.")
        })?;
        writer.write_image_data(rgba).map_err(|_| {
            CaptureCommandError::new("capture_failed", "Screenshot could not be encoded.")
        })?;
    }
    if bytes.is_empty() {
        return Err(CaptureCommandError::new(
            "capture_failed",
            "Screenshot could not be encoded.",
        ));
    }
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err(CaptureCommandError::new(
            "payload_too_large",
            "Screenshot exceeds the 25 MiB cap.",
        ));
    }
    Ok(bytes)
}

/// Converts a BGRA DIB buffer to RGBA and encodes it as PNG.
pub fn encode_png_bgra(width: u32, height: u32, bgra: &[u8]) -> CaptureResult<Vec<u8>> {
    let rgba = bgra_to_rgba(width, height, bgra)?;
    encode_png_rgba(width, height, &rgba)
}

/// Computes thumbnail dimensions preserving aspect ratio, bounded to the thumbnail caps.
/// Small sources are not upscaled.
pub fn thumbnail_dimensions(width: u32, height: u32) -> CaptureResult<(u32, u32)> {
    validate_dimensions(width, height)?;
    let scale = (f64::from(MAX_THUMBNAIL_WIDTH) / f64::from(width))
        .min(f64::from(MAX_THUMBNAIL_HEIGHT) / f64::from(height))
        .min(1.0);
    let target_width = ((f64::from(width) * scale).round() as u32)
        .clamp(1, MAX_THUMBNAIL_WIDTH);
    let target_height = ((f64::from(height) * scale).round() as u32)
        .clamp(1, MAX_THUMBNAIL_HEIGHT);
    Ok((target_width, target_height))
}

/// Resizes a tightly packed top-down BGRA bitmap using bounded nearest-neighbor sampling.
pub fn resize_bgra(
    width: u32,
    height: u32,
    bgra: &[u8],
    target_width: u32,
    target_height: u32,
) -> CaptureResult<Vec<u8>> {
    let expected = expected_bgra_len(width, height)?;
    if bgra.len() != expected {
        return Err(CaptureCommandError::new(
            "capture_failed",
            "Capture buffer size is invalid.",
        ));
    }
    validate_dimensions(target_width, target_height)?;
    if target_width > MAX_THUMBNAIL_WIDTH || target_height > MAX_THUMBNAIL_HEIGHT {
        return Err(CaptureCommandError::new(
            "capture_too_large",
            "Thumbnail dimensions exceed the allowed limit.",
        ));
    }
    if target_width == width && target_height == height {
        return Ok(bgra.to_vec());
    }
    let stride = usize::try_from(width)
        .ok()
        .and_then(|value| value.checked_mul(4))
        .ok_or_else(|| {
            CaptureCommandError::new(
                "capture_too_large",
                "Capture dimensions exceed the allowed limit.",
            )
        })?;
    let target_len = usize::try_from(target_width)
        .ok()
        .and_then(|value| value.checked_mul(target_height as usize))
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| {
            CaptureCommandError::new(
                "capture_too_large",
                "Capture dimensions exceed the allowed limit.",
            )
        })?;
    let mut out = Vec::with_capacity(target_len);
    for y in 0..target_height {
        let source_y = ((u64::from(y) * u64::from(height)) / u64::from(target_height))
            .min(u64::from(height.saturating_sub(1)));
        let row_start = usize::try_from(source_y).unwrap_or(0) * stride;
        for x in 0..target_width {
            let source_x = (u64::from(x) * u64::from(width)) / u64::from(target_width);
            let source_x = usize::try_from(source_x.min(u64::from(width.saturating_sub(1)))).unwrap_or(0);
            let offset = row_start + source_x * 4;
            out.extend_from_slice(&bgra[offset..offset + 4]);
        }
    }
    Ok(out)
}

/// Resizes and encodes a BGRA bitmap as a bounded live thumbnail PNG.
pub fn encode_thumbnail_bgra(
    width: u32,
    height: u32,
    bgra: &[u8],
) -> CaptureResult<(u32, u32, Vec<u8>)> {
    let (target_width, target_height) = thumbnail_dimensions(width, height)?;
    let resized = resize_bgra(width, height, bgra, target_width, target_height)?;
    let bytes = encode_png_bgra(target_width, target_height, &resized)?;
    if bytes.len() as u64 > MAX_THUMBNAIL_BYTES {
        return Err(CaptureCommandError::new(
            "payload_too_large",
            "Thumbnail exceeds the 512 KiB cap.",
        ));
    }
    Ok((target_width, target_height, bytes))
}
