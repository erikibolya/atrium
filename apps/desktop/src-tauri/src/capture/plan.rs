//! Pure capture planning for native backends: maps validated snapshot requests and sources to
//! bounded physical pixel rectangles using the shared multi-monitor/DPI geometry rules.

use super::error::{CaptureCommandError, CaptureResult};
use super::geometry::{self, RectF};
use super::image;
use super::media::{validate_snapshot_request, CaptureSourceInfo, SnapshotRequest};

/// Integer physical pixel rectangle (signed desktop origin, positive dimensions).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Resolved capture plan consumed by native capture drivers.
#[derive(Debug, Clone, PartialEq)]
pub struct CapturePlan {
    pub mode: String,
    pub source: CaptureSourceInfo,
    /// Physical desktop rect to capture for screen/region, or the full window rect for windows.
    pub target: PixelRect,
    /// Optional crop relative to the captured window bitmap (origin at 0,0).
    pub crop: Option<PixelRect>,
    /// Output pixel dimensions after any crop.
    pub width: u32,
    pub height: u32,
    pub logical_width: u32,
    pub logical_height: u32,
    pub scale_factor: f64,
}

fn physical_rect(rect: RectF) -> CaptureResult<PixelRect> {
    geometry::validate_rect(rect, "Capture rectangle")?;
    let left = rect.x.round();
    let top = rect.y.round();
    let right = (rect.x + rect.width).round();
    let bottom = (rect.y + rect.height).round();
    let width = (right - left).max(1.0);
    let height = (bottom - top).max(1.0);
    let bounds_ok = left.is_finite()
        && top.is_finite()
        && left >= f64::from(i32::MIN)
        && left <= f64::from(i32::MAX)
        && top >= f64::from(i32::MIN)
        && top <= f64::from(i32::MAX)
        && width <= f64::from(u32::MAX)
        && height <= f64::from(u32::MAX);
    if !bounds_ok {
        return Err(CaptureCommandError::new(
            "capture_too_large",
            "Capture dimensions exceed the allowed limit.",
        ));
    }
    let pixel_rect = PixelRect {
        x: left as i32,
        y: top as i32,
        width: width as u32,
        height: height as u32,
    };
    image::validate_dimensions(pixel_rect.width, pixel_rect.height)?;
    Ok(pixel_rect)
}

fn logical_dimension(pixels: u32, scale: f64) -> u32 {
    ((f64::from(pixels) / scale).round().max(1.0)) as u32
}

fn relative_window_crop(full: PixelRect, physical_region: RectF) -> CaptureResult<PixelRect> {
    let absolute = physical_rect(physical_region)?;
    let full_left = i64::from(full.x);
    let full_top = i64::from(full.y);
    let full_right = full_left + i64::from(full.width);
    let full_bottom = full_top + i64::from(full.height);
    let abs_left = i64::from(absolute.x);
    let abs_top = i64::from(absolute.y);
    let abs_right = abs_left + i64::from(absolute.width);
    let abs_bottom = abs_top + i64::from(absolute.height);
    let left = abs_left.max(full_left);
    let top = abs_top.max(full_top);
    let right = abs_right.min(full_right);
    let bottom = abs_bottom.min(full_bottom);
    if right <= left || bottom <= top {
        return Err(CaptureCommandError::new(
            "invalid_request",
            "Region must be within the capture source.",
        ));
    }
    let width = u32::try_from(right - left).map_err(|_| {
        CaptureCommandError::new(
            "capture_too_large",
            "Capture dimensions exceed the allowed limit.",
        )
    })?;
    let height = u32::try_from(bottom - top).map_err(|_| {
        CaptureCommandError::new(
            "capture_too_large",
            "Capture dimensions exceed the allowed limit.",
        )
    })?;
    image::validate_dimensions(width, height)?;
    Ok(PixelRect {
        x: u32::try_from(left - full_left).unwrap_or(0) as i32,
        y: u32::try_from(top - full_top).unwrap_or(0) as i32,
        width,
        height,
    })
}

/// Builds a capture plan for a validated request and validated source list.
pub fn build_plan(
    request: &SnapshotRequest,
    sources: &[CaptureSourceInfo],
) -> CaptureResult<CapturePlan> {
    validate_snapshot_request(request)?;
    let wanted_kind = if request.mode == "window" {
        "window"
    } else {
        "screen"
    };
    let source = match request.source_id.as_deref() {
        Some(id) => sources
            .iter()
            .find(|source| source.id == id)
            .cloned()
            .ok_or_else(|| {
                CaptureCommandError::new("invalid_source", "Capture source was not found.")
            })?,
        None => sources
            .iter()
            .filter(|source| source.kind == wanted_kind)
            .find(|source| source.primary)
            .or_else(|| sources.iter().find(|source| source.kind == wanted_kind))
            .cloned()
            .ok_or_else(|| {
                CaptureCommandError::new("invalid_source", "Capture source was not found.")
            })?,
    };
    if source.kind != wanted_kind {
        return Err(CaptureCommandError::new(
            "invalid_source",
            "Capture source does not match the capture mode.",
        ));
    }
    geometry::validate_rect(source.bounds, "Source bounds")?;
    let scale = geometry::validate_scale_factor(source.scale_factor)?;
    let full_physical = geometry::logical_to_physical_rect(source.bounds, scale)?;
    let full_rect = physical_rect(full_physical)?;

    let (target, crop, width, height) = match request.mode.as_str() {
        "screen" => (full_rect, None, full_rect.width, full_rect.height),
        "region" => {
            let region = request.region.ok_or_else(|| {
                CaptureCommandError::new(
                    "invalid_request",
                    "Region mode requires a normalized region.",
                )
            })?;
            let mapped = geometry::normalized_region_to_physical(source.bounds, region, scale)?;
            let rect = physical_rect(mapped)?;
            (rect, None, rect.width, rect.height)
        }
        "window" => match request.region {
            Some(region) => {
                let mapped = geometry::normalized_region_to_physical(source.bounds, region, scale)?;
                let crop = relative_window_crop(full_rect, mapped)?;
                (full_rect, Some(crop), crop.width, crop.height)
            }
            None => (full_rect, None, full_rect.width, full_rect.height),
        },
        _ => {
            return Err(CaptureCommandError::new(
                "invalid_request",
                "Capture mode must be screen, window or region.",
            ));
        }
    };
    image::validate_dimensions(width, height)?;
    Ok(CapturePlan {
        mode: request.mode.clone(),
        source,
        target,
        crop,
        width,
        height,
        logical_width: logical_dimension(width, scale),
        logical_height: logical_dimension(height, scale),
        scale_factor: scale,
    })
}
