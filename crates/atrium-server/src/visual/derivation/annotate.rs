//! Parent: `annotate::render(&mut rgba, w, h, kind, &annotations, deadline)?`
//! paints validated screenshot annotations in place on tightly packed straight
//! RGBA8 at natural size. Encode as RGBA PNG only on Some(()); discard the
//! scratch buffer on None (including partial work). Keep the original untouched.

use std::f64::consts::{PI, TAU};
use std::time::Instant;

use atrium_contracts::capture::{Annotation, AnnotationShape, CaptureKind, MAX_FREEHAND_POINTS};
use atrium_core::visual::DEFAULT_MAX_ANNOTATIONS;

// Charge both candidate pixels and compositing spans, including empty space.
const WORK: usize = 32 * 1024 * 1024;
type PixelPoint = (f64, f64);

pub(super) fn render(
    rgba: &mut [u8],
    w: u32,
    h: u32,
    kind: CaptureKind,
    annotations: &[Annotation],
    deadline: Instant,
) -> Option<()> {
    let count = u64::from(w) * u64::from(h);
    if kind != CaptureKind::Screenshot
        || annotations.is_empty()
        || annotations.len() > DEFAULT_MAX_ANNOTATIONS
        || w.min(h) == 0
        || w.max(h) > 8192
        || count > 4096 * 2160
        || rgba.len() != usize::try_from(count * 4).ok()?
        || Instant::now() >= deadline
    {
        return None;
    }
    let mut mask = Mask {
        w,
        h,
        coverage: vec![0; rgba.len() / 4],
        spans: vec![(w, 0); h as usize],
        remaining: WORK,
        deadline,
    };
    for annotation in annotations {
        let style = &annotation.style;
        if annotation.time.is_some()
            || style.color.len() != 7
            || !(0.0..=1.0).contains(&style.opacity)
            || !(0.0 < style.stroke_width && style.stroke_width <= 1.0)
        {
            return None;
        }
        let hex = style.color.strip_prefix('#')?;
        if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let [_, red, green, blue] = u32::from_str_radix(hex, 16).ok()?.to_be_bytes();
        mask.draw(
            rgba,
            &annotation.shape,
            [red, green, blue],
            style.opacity,
            style.stroke_width,
        )?;
    }
    (Instant::now() < deadline).then_some(())
}

// Union the round-capped segments of one path before source-over blending.
// Track only the affected horizontal span per row to avoid full-frame clears.
struct Mask {
    w: u32,
    h: u32,
    coverage: Vec<u8>,
    spans: Vec<(u32, u32)>,
    remaining: usize,
    deadline: Instant,
}

impl Mask {
    fn charge(&mut self, amount: usize) -> Option<()> {
        self.remaining = self.remaining.checked_sub(amount)?;
        (Instant::now() < self.deadline).then_some(())
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn paint(
        &mut self,
        a: PixelPoint,
        b: PixelPoint,
        pad: f64,
        sample: impl Fn(f64, f64) -> f64,
    ) -> Option<()> {
        // Float-to-unsigned casts saturate at zero; clip the far edges too.
        let left = ((a.0.min(b.0) - pad).floor() as u32).min(self.w);
        let right = ((a.0.max(b.0) + pad).ceil() as u32).min(self.w);
        let top = ((a.1.min(b.1) - pad).floor() as u32).min(self.h);
        let bottom = ((a.1.max(b.1) + pad).ceil() as u32).min(self.h);
        for y in top..bottom {
            self.charge((right - left) as usize + 1)?;
            let span = &mut self.spans[y as usize];
            span.0 = span.0.min(left);
            span.1 = span.1.max(right);
            for x in left..right {
                let value = sample(f64::from(x) + 0.5, f64::from(y) + 0.5);
                let cell = &mut self.coverage[(y * self.w + x) as usize];
                *cell = (*cell).max((value.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
        }
        Some(())
    }

    fn flush(&mut self, rgba: &mut [u8], color: [u8; 3], opacity: f64) -> Option<()> {
        self.charge(self.h as usize)?;
        for y in 0..self.h {
            let (left, right) = std::mem::replace(&mut self.spans[y as usize], (self.w, 0));
            if left >= right {
                continue;
            }
            self.charge((right - left) as usize)?;
            for x in left..right {
                let i = (y * self.w + x) as usize;
                let coverage = std::mem::take(&mut self.coverage[i]);
                if coverage != 0 {
                    blend(
                        &mut rgba[i * 4..i * 4 + 4],
                        color,
                        opacity * f64::from(coverage) / 255.0,
                    );
                }
            }
        }
        Some(())
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn line(&mut self, a: PixelPoint, b: PixelPoint, radius: f64) -> Option<()> {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let length2 = dx * dx + dy * dy;
        // Tile long diagonals so a narrow stroke doesn't scan its entire box.
        let steps = ((dx.abs().max(dy.abs()) / (32.0 + radius * 2.0)).ceil() as u32).clamp(1, 256);
        let mut start = a;
        for step in 1..=steps {
            let fraction = f64::from(step) / f64::from(steps);
            let end = (a.0 + dx * fraction, a.1 + dy * fraction);
            self.paint(start, end, radius + 0.5, |x, y| {
                let (x, y) = (x - a.0, y - a.1);
                let projection =
                    ((x * dx + y * dy) / length2.max(f64::MIN_POSITIVE)).clamp(0.0, 1.0);
                let (x, y) = (x - projection * dx, y - projection * dy);
                // Pixel-centre coverage ramp, including fractional widths.
                (radius + 0.5 - (x * x + y * y).sqrt()).min(2.0 * radius)
            })?;
            start = end;
        }
        Some(())
    }

    // Natural-pixel formulas from packages/annotations/src/render-plan.ts.
    fn draw(
        &mut self,
        rgba: &mut [u8],
        shape: &AnnotationShape,
        color: [u8; 3],
        opacity: f64,
        stroke: f64,
    ) -> Option<()> {
        let (natural_width, natural_height) = (f64::from(self.w), f64::from(self.h));
        let short = natural_width.min(natural_height);
        let radius = stroke * short / 2.0;
        let point =
            |p: &atrium_contracts::capture::Point| (p.x * natural_width, p.y * natural_height);
        match shape {
            AnnotationShape::Rectangle {
                x,
                y,
                width,
                height,
            } => {
                let (left, top) = (x * natural_width, y * natural_height);
                let (right, bottom) = (left + width * natural_width, top + height * natural_height);
                self.line((left, top), (right, top), radius)?;
                self.line((right, top), (right, bottom), radius)?;
                self.line((right, bottom), (left, bottom), radius)?;
                self.line((left, bottom), (left, top), radius)?;
            }
            AnnotationShape::Ellipse {
                x,
                y,
                width,
                height,
            } => {
                let (rx, ry) = (width * natural_width / 2.0, height * natural_height / 2.0);
                let (cx, cy) = (
                    (x + width / 2.0) * natural_width,
                    (y + height / 2.0) * natural_height,
                );
                // Inscribed chords with at most 1/32 pixel deviation:
                // max_radius * (angle_step)^2 / 8. Include all four extrema.
                let mut n = 16;
                while n < 1024 && rx.max(ry) * (TAU / f64::from(n)).powi(2) > 0.25 {
                    n *= 2;
                }
                let mut last = (cx + rx, cy);
                for i in 1..=n {
                    let (sin, cos) = (TAU * f64::from(i) / f64::from(n)).sin_cos();
                    let next = (cx + rx * cos, cy + ry * sin);
                    self.line(last, next, radius)?;
                    last = next;
                }
            }
            AnnotationShape::Freehand { points, closed } => {
                if !(2..=MAX_FREEHAND_POINTS).contains(&points.len()) {
                    return None;
                }
                for pair in points.windows(2) {
                    self.line(point(&pair[0]), point(&pair[1]), radius)?;
                }
                if *closed {
                    self.line(point(points.last()?), point(points.first()?), radius)?;
                }
            }
            AnnotationShape::Arrow { from, to } => {
                let (a, b) = (point(from), point(to));
                self.line(a, b, radius)?;
                self.flush(rgba, color, opacity)?;
                // The extension fills a separate triangle at +/- pi/7.
                let (sin, cos) = (b.1 - a.1).atan2(b.0 - a.0).sin_cos();
                let size = 0.016 * short;
                let (spread, base) = (PI / 7.0).sin_cos();
                self.paint(b, b, size, |x, y| {
                    let (x, y) = (b.0 - x, b.1 - y);
                    let along = x * cos + y * sin;
                    let across = (y * cos - x * sin).abs();
                    0.5 + (size * base - along).min(along * spread - across * base)
                })?;
            }
            AnnotationShape::Pin { x, y, number } => {
                let center = (x * natural_width, y * natural_height);
                let r = 0.012 * short;
                self.paint(center, center, r + 0.5, |x, y| {
                    r + 0.5 - (x - center.0).hypot(y - center.1)
                })?;
                self.flush(rgba, color, opacity)?;
                self.digits(center, r, *number)?;
                let [red, green, blue] = color.map(u32::from);
                let ink = if 299 * red + 587 * green + 114 * blue >= 128_000 {
                    0
                } else {
                    255
                };
                return self.flush(rgba, [ink; 3], opacity);
            }
        }
        self.flush(rgba, color, opacity)
    }

    fn digits(&mut self, center: PixelPoint, radius: f64, number: u32) -> Option<()> {
        // 3x5 decimal bitmaps only. No font loading or user text.
        const DIGITS: [[u8; 5]; 10] = [
            [7, 5, 5, 5, 7],
            [2, 6, 2, 2, 7],
            [7, 1, 7, 4, 7],
            [7, 1, 7, 1, 7],
            [5, 5, 7, 1, 1],
            [7, 4, 7, 1, 7],
            [7, 4, 7, 5, 7],
            [7, 1, 2, 2, 2],
            [7, 5, 7, 5, 7],
            [7, 5, 7, 1, 7],
        ];
        let label = number.to_string();
        let width = f64::from(u32::try_from(label.len()).ok()? * 4 - 1);
        let scale = (radius / 5.0).min(1.6 * radius / width).floor().max(1.0);
        let mut left = (center.0 - width * scale / 2.0).round();
        let top = (center.1 - 2.5 * scale).round();
        for digit in label.bytes() {
            let mut y = top;
            for bits in DIGITS[usize::from(digit - b'0')] {
                for col in 0..3 {
                    if bits & (4 >> col) != 0 {
                        let x = left + f64::from(col) * scale;
                        self.paint((x, y), (x + scale, y + scale), 0.0, |_, _| 1.0)?;
                    }
                }
                y += scale;
            }
            left += 4.0 * scale;
        }
        Some(())
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn blend(dst: &mut [u8], color: [u8; 3], alpha: f64) {
    let background = (1.0 - alpha) * f64::from(dst[3]) / 255.0;
    let total = alpha + background;
    if alpha == 0.0 {
        return;
    }
    for (channel, src) in dst.iter_mut().zip(color) {
        *channel =
            ((alpha * f64::from(src) + background * f64::from(*channel)) / total).round() as u8;
    }
    dst[3] = (255.0 * total).round() as u8;
}

#[cfg(test)]
mod tests {
    use super::*;
    use atrium_contracts::capture::{AnnotationStyle, Point};
    use atrium_contracts::ids::AnnotationId;
    use std::time::Duration;

    fn mark(shape: AnnotationShape, color: &str) -> Annotation {
        Annotation {
            id: AnnotationId::from_uuid(uuid::Uuid::now_v7()),
            shape,
            style: AnnotationStyle {
                color: color.into(),
                stroke_width: 0.003,
                opacity: 1.0,
            },
            note: None,
            time: None,
            author: None,
            created_at: None,
        }
    }

    fn deadline() -> Instant {
        Instant::now() + Duration::from_secs(10)
    }

    fn image(marks: &[Annotation]) -> Vec<u8> {
        let mut pixels = vec![0; 1000 * 500 * 4];
        render(
            &mut pixels,
            1000,
            500,
            CaptureKind::Screenshot,
            marks,
            deadline(),
        )
        .unwrap();
        pixels
    }

    fn pixel(image: &[u8], x: usize, y: usize) -> [u8; 4] {
        let offset = (y * 1000 + x) * 4;
        image[offset..offset + 4].try_into().unwrap()
    }

    #[test]
    fn shared_render_plan_at_1000_by_500() {
        // packages/annotations/src/test/render-plan.test.ts
        let start = Point { x: 0.1, y: 0.1 };
        let marks = [
            mark(
                AnnotationShape::Rectangle {
                    x: 0.1,
                    y: 0.2,
                    width: 0.3,
                    height: 0.25,
                },
                "#f43f5e",
            ),
            mark(
                AnnotationShape::Ellipse {
                    x: 0.2,
                    y: 0.3,
                    width: 0.2,
                    height: 0.1,
                },
                "#14b8a6",
            ),
            mark(
                AnnotationShape::Arrow {
                    from: start,
                    to: Point { x: 0.8, y: 0.7 },
                },
                "#3b82f6",
            ),
            mark(
                AnnotationShape::Freehand {
                    points: vec![start, Point { x: 0.2, y: 0.15 }, Point { x: 0.3, y: 0.1 }],
                    closed: false,
                },
                "#facc15",
            ),
            mark(
                AnnotationShape::Pin {
                    x: 0.42,
                    y: 0.33,
                    number: 1,
                },
                "#f43f5e",
            ),
        ];
        let img = image(&marks);
        for (x, y) in [(100, 150), (250, 100), (250, 225), (400, 210)] {
            assert_eq!(pixel(&img, x, y), [244, 63, 94, 191]); // stroke 1.5
        }
        for (x, y) in [(200, 175), (300, 150), (300, 200)] {
            assert_eq!(pixel(&img, x, y)[..3], [20, 184, 166]);
        }
        // The ellipse's right extremum overlays the rectangle's right edge.
        let ellipse = image(&marks[1..2]);
        assert_eq!(pixel(&ellipse, 399, 175)[..3], [20, 184, 166]);
        assert_eq!(pixel(&img, 399, 175)[..3], [55, 165, 155]);
        for (x, y) in [(300, 175), (200, 150), (250, 50), (801, 350), (426, 165)] {
            assert_eq!(pixel(&img, x, y), [0; 4]);
        }
        for (x, y) in [(450, 200), (793, 349), (799, 349)] {
            assert_eq!(pixel(&img, x, y)[..3], [59, 130, 246]); // shaft, wing, tip
        }
        for (x, y) in [(150, 62), (200, 75), (250, 62)] {
            assert_eq!(pixel(&img, x, y)[..3], [250, 204, 21]);
        }
        assert_eq!(pixel(&img, 424, 165), [244, 63, 94, 255]);
        assert_eq!(pixel(&img, 420, 165), [255; 4]);
    }

    #[test]
    fn pin_uses_stored_digits_only() {
        let mut pin = mark(
            AnnotationShape::Pin {
                x: 0.42,
                y: 0.33,
                number: 42,
            },
            "#FFFFFF",
        );
        let plain = image(std::slice::from_ref(&pin));
        pin.note = Some("99: do not paint this".into());
        assert_eq!(plain, image(&[pin]));
        for (row, bits) in ["1010111", "1010001", "1110111", "0010100", "0010111"]
            .iter()
            .enumerate()
        {
            for (col, bit) in bits.bytes().enumerate() {
                let expected = if bit == b'1' {
                    [0, 0, 0, 255]
                } else {
                    [255; 4]
                };
                assert_eq!(pixel(&plain, 417 + col, 163 + row), expected);
            }
        }
    }

    #[test]
    fn closed_path_clips_at_edges_and_blends_once_per_path() {
        let mut path = mark(
            AnnotationShape::Freehand {
                points: vec![
                    Point { x: 0.0, y: 0.0 },
                    Point { x: 0.5, y: 0.0 },
                    Point { x: 1.0, y: 1.0 },
                ],
                closed: true,
            },
            "#FF0000",
        );
        path.style.stroke_width = 0.01;
        path.style.opacity = 0.5;
        let red = image(std::slice::from_ref(&path));
        for (x, y) in [(0, 0), (499, 0), (500, 250), (999, 499)] {
            assert_eq!(pixel(&red, x, y), [255, 0, 0, 128]);
        }
        let mut blue = path.clone();
        blue.style.color = "#0000FF".into();
        assert_eq!(pixel(&image(&[path, blue]), 500, 250), [85, 0, 170, 192]);
    }

    #[test]
    fn unsupported_inputs_and_expired_deadline_leave_buffer_untouched() {
        let marks = [mark(
            AnnotationShape::Pin {
                x: 0.5,
                y: 0.5,
                number: 1,
            },
            "#ff0000",
        )];
        let mut rgba = [77; 64];
        assert!(render(&mut rgba, 4, 4, CaptureKind::Video, &marks, deadline()).is_none());
        assert!(
            render(
                &mut rgba,
                4,
                4,
                CaptureKind::Screenshot,
                &marks,
                Instant::now()
            )
            .is_none()
        );
        assert!(render(&mut rgba, 4, 5, CaptureKind::Screenshot, &marks, deadline()).is_none());
        assert!(render(&mut rgba, 4, 4, CaptureKind::Screenshot, &[], deadline()).is_none());
        assert_eq!(rgba, [77; 64]);
    }

    #[test]
    fn repeated_segments_exhaust_candidate_budget_before_compositing() {
        let mut mask = Mask {
            w: 100,
            h: 50,
            coverage: vec![0; 5000],
            spans: vec![(100, 0); 50],
            remaining: 1000,
            deadline: deadline(),
        };
        let a = Point { x: 0.0, y: 0.5 };
        let b = Point { x: 1.0, y: 0.5 };
        let mut pixels = vec![0; 5000 * 4];
        let path = AnnotationShape::Freehand {
            points: vec![a, b, a, b, a, b],
            closed: false,
        };
        assert!(mask.draw(&mut pixels, &path, [255; 3], 1.0, 0.04).is_none());
        assert!(mask.remaining < 50);
        assert!(mask.coverage.iter().any(|&v| v != 0));
        assert!(pixels.iter().all(|&v| v == 0));
    }
}
