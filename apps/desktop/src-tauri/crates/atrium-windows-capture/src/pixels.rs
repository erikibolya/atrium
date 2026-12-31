//! Compact, top-down WGC BGRA8 (premultiplied) to top-down MF NV12.
#![forbid(unsafe_code)]

use crate::{Error, MAX_HEIGHT, MAX_SOURCE_EDGE, MAX_SOURCE_PIXELS, MAX_WIDTH};

fn source_pixels((w, h): (u32, u32)) -> Result<u64, Error> {
    let count = u64::from(w) * u64::from(h);
    if w > MAX_SOURCE_EDGE || h > MAX_SOURCE_EDGE || count > MAX_SOURCE_PIXELS {
        return Err(Error::TooLarge);
    }
    if w < 2 || h < 2 {
        return Err(Error::InvalidSettings);
    }
    Ok(count)
}

// Both factors of n are bounded by MAX_SOURCE_EDGE (8192).
fn project(n: u32, d: u32) -> Result<u32, Error> {
    if n < 2 * d {
        Err(Error::InvalidSettings)
    } else {
        Ok(((n + d) / d) & !1)
    }
}

/// Fit inside even bounds without upscaling. Round the other axis to the
/// nearest even pixel count; reject a projection smaller than two pixels.
pub fn output_size(source: (u32, u32), limits: (u32, u32)) -> Result<(u32, u32), Error> {
    source_pixels(source)?;
    if limits.0 > MAX_WIDTH || limits.1 > MAX_HEIGHT {
        return Err(Error::InvalidSettings);
    }
    let (sw, sh) = source;
    let w = sw.min(limits.0) & !1;
    let h = sh.min(limits.1) & !1;
    if w * sh <= h * sw {
        Ok((w, project(w * sh, sw)?))
    } else {
        Ok((project(h * sw, sh)?, h))
    }
}

// Composite over black. Clamp even malformed premultiplied channels before
// filtering, so hidden RGB at alpha zero cannot affect either plane.
#[inline]
fn rgb(p: &[u8]) -> [i32; 3] {
    let a = p[3];
    [p[2].min(a), p[1].min(a), p[0].min(a)].map(i32::from)
}

#[inline]
fn sample(rows: &[u8], stride: usize, left: usize, right: usize) -> [i32; 3] {
    if rows.len() == stride && right - left == 4 {
        return rgb(&rows[left..right]);
    }
    // Common 4K -> Full HD path: fixed 2x2 filter without per-channel division.
    if rows.len() == 2 * stride && right - left == 8 {
        let a = rgb(&rows[left..]);
        let b = rgb(&rows[left + 4..]);
        let c = rgb(&rows[stride + left..]);
        let d = rgb(&rows[stride + left + 4..]);
        return std::array::from_fn(|i| (a[i] + b[i] + c[i] + d[i] + 2) >> 2);
    }
    let mut sum = [0; 3];
    let mut count = 0;
    // Each box covers at most a quarter of the source (plus rounding).
    for row in rows.chunks_exact(stride) {
        for pixel in row[left..right].chunks_exact(4) {
            let [r, g, b] = rgb(pixel);
            sum[0] += r;
            sum[1] += g;
            sum[2] += b;
            count += 1;
        }
    }
    sum.map(|v| (v + count / 2) / count)
}

/// BT.709 limited range: Y 16..235 followed by interleaved Cb,Cr 16..240.
/// Integer box boundaries partition the full frame. Each input pixel is read
/// once, with a fixed column table and only the returned frame on the heap.
pub fn nv12(bgra: &[u8], source: (u32, u32), output: (u32, u32)) -> Result<Vec<u8>, Error> {
    let pixels = source_pixels(source)?;
    let (sw, sh) = source;
    let (w, h) = output;
    if w < 2
        || h < 2
        || w > MAX_WIDTH
        || h > MAX_HEIGHT
        || w > sw
        || h > sh
        || w % 2 != 0
        || h % 2 != 0
    {
        return Err(Error::InvalidSettings);
    }
    // Either axis may have been rounded by output_size, by at most one pixel.
    if (project(w * sh, sw) != Ok(h) && project(h * sw, sh) != Ok(w))
        || bgra.len() as u64 != pixels * 4
    {
        return Err(Error::InvalidSettings);
    }
    let (w, h, stride) = (w as usize, h as usize, sw as usize * 4);
    let area = w * h;
    let len = area + area / 2;
    let mut frame = Vec::new();
    frame.try_reserve_exact(len).map_err(|_| Error::TooLarge)?;
    frame.resize(len, 0);
    let (luma, chroma) = frame.split_at_mut(area);
    let mut columns = [0; MAX_WIDTH as usize + 1];
    for (x, col) in columns[..=w].iter_mut().enumerate() {
        *col = ((x * sw as usize + w / 2) / w) * 4;
    }
    let row = |y: usize| ((y * sh as usize + h / 2) / h) * stride;
    for y in (0..h).step_by(2) {
        let top = &bgra[row(y)..row(y + 1)];
        let bottom = &bgra[row(y + 1)..row(y + 2)];
        for x in (0..w).step_by(2) {
            let mut r = 0;
            let mut g = 0;
            let mut b = 0;
            for (dy, rows) in [top, bottom].into_iter().enumerate() {
                for dx in x..x + 2 {
                    let [red, green, blue] = sample(rows, stride, columns[dx], columns[dx + 1]);
                    // Q16 BT.709 (Kr=.2126, Kb=.0722), scaled by 219/255.
                    let value = 11966 * red + 40254 * green + 4064 * blue;
                    luma[(y + dy) * w + dx] = (16 + ((value + 32768) >> 16)) as u8;
                    r += red;
                    g += green;
                    b += blue;
                }
            }
            // Q16 scaled by 224/255. Average all four contributions before
            // rounding (two additional shift bits); keep neutral gray exact.
            let uv = y / 2 * w + x;
            let cb = -6596 * r - 22188 * g + 28784 * b;
            let cr = 28784 * r - 26145 * g - 2639 * b;
            chroma[uv] = (128 + ((cb + 131072) >> 18)) as u8;
            chroma[uv + 1] = (128 + ((cr + 131072) >> 18)) as u8;
        }
    }
    Ok(frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMITS: (u32, u32) = (MAX_WIDTH, MAX_HEIGHT);
    const BLACK: [u8; 4] = [0, 0, 0, 255];
    const WHITE: [u8; 4] = [255; 4];
    const RED: [u8; 4] = [0, 0, 255, 255];
    const GREEN: [u8; 4] = [0, 255, 0, 255];
    const BLUE: [u8; 4] = [255, 0, 0, 255];

    #[test]
    fn fits_landscape_portrait_and_odd_sizes() {
        for (source, limits, expected) in [
            ((3840, 2160), LIMITS, LIMITS),
            ((4096, 2160), LIMITS, (1920, 1012)),
            ((1080, 1920), LIMITS, (608, 1080)),
            ((641, 481), LIMITS, (640, 480)),
            ((800, 600), (401, 599), (400, 300)),
            ((2, 2), LIMITS, (2, 2)),
        ] {
            assert_eq!(output_size(source, limits), Ok(expected));
        }
    }

    #[test]
    fn rejects_degenerate_oversize_or_inconsistent_frames() {
        for source in [
            (0, 0),
            (1, 2),
            (8192, 2),
            (8193, 10),
            (4096, 2161),
            (u32::MAX, u32::MAX),
        ] {
            assert!(output_size(source, LIMITS).is_err());
            assert!(nv12(&[], source, (2, 2)).is_err());
        }
        for limits in [(0, 2), (2, 1), (MAX_WIDTH + 1, 2), (2, u32::MAX)] {
            assert!(output_size((4, 4), limits).is_err());
        }
        for out in [(0, 0), (3, 3), (2, 4), (6, 6), (u32::MAX, 2)] {
            assert!(nv12(&[0; 64], (4, 4), out).is_err());
        }
        assert!(nv12(&[0; 32], (4, 2), (2, 2)).is_err());
        for len in [0, 15, 17, 24] {
            assert!(nv12(&[0; 24][..len], (2, 2), (2, 2)).is_err());
        }
    }

    #[test]
    fn limited_range_primaries_and_premultiplied_alpha() {
        for (pixel, y, u, v) in [
            (BLACK, 16, 128, 128),
            (WHITE, 235, 128, 128),
            (RED, 63, 102, 240),
            (GREEN, 173, 42, 26),
            (BLUE, 32, 240, 118),
            ([255, 32, 99, 0], 16, 128, 128),
            ([0, 0, 128, 128], 39, 115, 184),
            ([0, 0, 255, 128], 39, 115, 184),
        ] {
            assert_eq!(
                nv12(&pixel.repeat(4), (2, 2), (2, 2)).unwrap(),
                [y, y, y, y, u, v]
            );
        }
    }

    #[test]
    fn top_down_planes_and_two_by_two_chroma() {
        let input = [
            RED, GREEN, BLUE, BLUE, BLACK, BLUE, BLUE, BLUE, RED, RED, GREEN, GREEN, RED, RED,
            GREEN, GREEN,
        ];
        assert_eq!(
            nv12(input.as_flattened(), (4, 4), (4, 4)).unwrap(),
            [
                63, 173, 32, 32, 16, 32, 32, 32, 63, 63, 173, 173, 63, 63, 173, 173, 128, 128, 240,
                118, 102, 240, 42, 26,
            ]
        );
    }

    #[test]
    fn odd_source_includes_edges_and_masks_before_averaging() {
        let mut input = [[255, 0, 255, 0]; 9];
        input[0] = WHITE;
        input[8] = WHITE;
        assert_eq!(
            nv12(input.as_flattened(), (3, 3), (2, 2)).unwrap(),
            [71, 16, 16, 235, 128, 128]
        );
    }

    #[test]
    fn converts_4k_to_compact_full_hd() {
        let input = [BLACK, WHITE].repeat(3840 * 2160 / 2);
        let frame = nv12(input.as_flattened(), (3840, 2160), LIMITS).unwrap();
        assert_eq!(frame.len(), 1920 * 1080 * 3 / 2);
        let (y, uv) = frame.split_at(1920 * 1080);
        assert!(y.iter().all(|&v| v == 126));
        assert!(uv.iter().all(|&v| v == 128));
    }
}
