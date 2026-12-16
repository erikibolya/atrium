//! Pure multi-monitor/DPI coordinate math for the capture engine.
//!
//! Monitor bounds are logical (CSS/device-independent) pixels with arbitrary signed origins
//! (multi-monitor layouts can have negative coordinates). Physical pixels are derived by the
//! monitor's scale factor. Region selections are normalized `[0, 1]` floats relative to the
//! source bounds so the UI math is DPI-independent.

use serde::{Deserialize, Serialize};

use super::error::{CaptureCommandError, CaptureResult};

/// Logical or physical rectangle in pixels. Signed origin; positive dimensions.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RectF {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl RectF {
    #[must_use]
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && self.width.is_finite()
            && self.height.is_finite()
            && self.width > 0.0
            && self.height > 0.0
    }

    #[must_use]
    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    #[must_use]
    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }

    #[must_use]
    pub fn contains_point(&self, x: f64, y: f64) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }
}

/// Monitor descriptor used for source enumeration/DPI mapping.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MonitorInfo {
    pub id: String,
    pub bounds: RectF,
    pub scale_factor: f64,
    pub primary: bool,
}

/// Validates a device scale factor in `(0, 8]`.
pub fn validate_scale_factor(scale: f64) -> CaptureResult<f64> {
    if !scale.is_finite() || scale <= 0.0 || scale > 8.0 {
        return Err(CaptureCommandError::new(
            "invalid_scale_factor",
            "Scale factor must be finite and in (0, 8].",
        ));
    }
    Ok(scale)
}

/// Validates a rectangle with finite coordinates and positive dimensions.
pub fn validate_rect(rect: RectF, label: &str) -> CaptureResult<RectF> {
    if !rect.is_valid() {
        return Err(CaptureCommandError::new(
            "invalid_bounds",
            format!("{label} must have finite coordinates and positive width/height."),
        ));
    }
    Ok(rect)
}

/// Validates a normalized region (`[0,1]`, positive size, contained within `[0,1]^2`).
pub fn validate_normalized_region(region: RectF) -> CaptureResult<RectF> {
    const EPSILON: f64 = 1e-9;
    if !region.is_valid() {
        return Err(CaptureCommandError::new(
            "invalid_region",
            "Region must have finite coordinates and positive width/height.",
        ));
    }
    if region.x < 0.0
        || region.y < 0.0
        || region.x > 1.0
        || region.y > 1.0
        || region.right() > 1.0 + EPSILON
        || region.bottom() > 1.0 + EPSILON
    {
        return Err(CaptureCommandError::new(
            "invalid_region",
            "Region must stay within normalized bounds [0, 1].",
        ));
    }
    Ok(region)
}

/// Converts a logical rectangle to physical pixels using a monitor scale factor.
pub fn logical_to_physical_rect(rect: RectF, scale_factor: f64) -> CaptureResult<RectF> {
    validate_rect(rect, "Rectangle")?;
    let scale = validate_scale_factor(scale_factor)?;
    let converted = RectF::new(
        rect.x * scale,
        rect.y * scale,
        rect.width * scale,
        rect.height * scale,
    );
    validate_rect(converted, "Physical rectangle")
}

/// Converts a physical pixel rectangle back to logical pixels.
pub fn physical_to_logical_rect(rect: RectF, scale_factor: f64) -> CaptureResult<RectF> {
    validate_rect(rect, "Rectangle")?;
    let scale = validate_scale_factor(scale_factor)?;
    let converted = RectF::new(
        rect.x / scale,
        rect.y / scale,
        rect.width / scale,
        rect.height / scale,
    );
    validate_rect(converted, "Logical rectangle")
}

/// Maps a normalized region onto logical source bounds.
pub fn normalized_region_to_logical(bounds: RectF, region: RectF) -> CaptureResult<RectF> {
    validate_rect(bounds, "Source bounds")?;
    validate_normalized_region(region)?;
    let mapped = RectF::new(
        bounds.x + region.x * bounds.width,
        bounds.y + region.y * bounds.height,
        region.width * bounds.width,
        region.height * bounds.height,
    );
    validate_rect(mapped, "Mapped region")
}

/// Maps a normalized region onto physical source bounds (multi-monitor/DPI aware).
pub fn normalized_region_to_physical(
    bounds: RectF,
    region: RectF,
    scale_factor: f64,
) -> CaptureResult<RectF> {
    let logical = normalized_region_to_logical(bounds, region)?;
    logical_to_physical_rect(logical, scale_factor)
}

/// Whether `inner` is fully contained by `outer` (with float epsilon).
#[must_use]
pub fn rect_contains(outer: RectF, inner: RectF) -> bool {
    const EPSILON: f64 = 1e-6;
    outer.is_valid()
        && inner.is_valid()
        && inner.x >= outer.x - EPSILON
        && inner.y >= outer.y - EPSILON
        && inner.right() <= outer.right() + EPSILON
        && inner.bottom() <= outer.bottom() + EPSILON
}

/// Finds the monitor containing a logical desktop point (first match, primary preferred).
#[must_use]
pub fn monitor_at_point(monitors: &[MonitorInfo], x: f64, y: f64) -> Option<usize> {
    let mut fallback: Option<usize> = None;
    for (index, monitor) in monitors.iter().enumerate() {
        if monitor.bounds.is_valid() && monitor.bounds.contains_point(x, y) {
            if monitor.primary {
                return Some(index);
            }
            if fallback.is_none() {
                fallback = Some(index);
            }
        }
    }
    fallback
}

/// Clamps a logical selection rectangle to the intersection with monitor bounds.
#[must_use]
pub fn clamp_rect_to_bounds(bounds: RectF, rect: RectF) -> Option<RectF> {
    if !bounds.is_valid() || !rect.is_valid() {
        return None;
    }
    let left = rect.x.max(bounds.x);
    let top = rect.y.max(bounds.y);
    let right = rect.right().min(bounds.right());
    let bottom = rect.bottom().min(bounds.bottom());
    if right <= left || bottom <= top {
        return None;
    }
    Some(RectF::new(left, top, right - left, bottom - top))
}

/// Returns the primary monitor index, falling back to the first monitor.
#[must_use]
pub fn primary_monitor_index(monitors: &[MonitorInfo]) -> Option<usize> {
    monitors
        .iter()
        .position(|monitor| monitor.primary)
        .or_else(|| (!monitors.is_empty()).then_some(0))
}
