//! Decode an eligible PNG once. A thumbnail-only request never needs a
//! full-resolution buffer. No source chunks or note strings are reproduced.

use std::io::Cursor;
use std::time::{Duration, Instant};

use atrium_contracts::visual::CaptureUploadMetadata;

use super::{Image, Kind, Preview, annotate};
use crate::artifacts::ArtifactStore;
use crate::visual::media::VisualConfig;

const EDGE: u32 = 320;

fn append(pixels: &mut Vec<u8>, sample: &[u8]) {
    match sample {
        [_, _, _, 0] => pixels.extend_from_slice(&[0; 4]),
        [r, g, b] => pixels.extend_from_slice(&[*r, *g, *b, 255]),
        rgba => pixels.extend_from_slice(rgba),
    }
}

fn image(width: u32, height: u32, kind: Kind) -> Image {
    Image {
        kind,
        width,
        height,
        pixels: Vec::with_capacity((width * height * 4) as usize),
    }
}

fn thumbnail(w: u32, h: u32) -> Image {
    let scale = w.max(h).max(EDGE);
    let width = ((w * EDGE + scale / 2) / scale).max(1);
    let height = ((h * EDGE + scale / 2) / scale).max(1);
    image(width, height, Kind::Thumbnail)
}

pub(super) fn prepare(
    store: &ArtifactStore,
    config: &VisualConfig,
    metadata: &CaptureUploadMetadata,
    bytes: &[u8],
) -> Option<Vec<Preview>> {
    let (w, h) = (metadata.media.width, metadata.media.height);
    let draw = config.png_annotated && !metadata.annotations.is_empty();
    if (!config.png_thumbnails && !draw)
        || w.min(h) == 0
        || w.max(h) > 8192
        || u64::from(w) * u64::from(h) > 4096 * 2160
    {
        return None;
    }
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut input = Cursor::new(bytes);
    let mut decoder = png::Decoder::new(&mut input);
    decoder.set_limits(png::Limits {
        bytes: 4 * 1024 * 1024,
    });
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder.ignore_checksums(false);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let info = reader.info();
    if info.is_animated() || info.interlaced || (info.width, info.height) != (w, h) {
        return None;
    }
    let (color, depth) = reader.output_color_type();
    if depth != png::BitDepth::Eight || !matches!(color, png::ColorType::Rgb | png::ColorType::Rgba)
    {
        return None;
    }
    let mut thumb = config.png_thumbnails.then(|| thumbnail(w, h));
    let mut canvas = draw.then(|| image(w, h, Kind::Annotated));
    let mut next = 0;
    for y in 0..h {
        if Instant::now() >= deadline {
            return None;
        }
        let row = reader.next_row().ok()??;
        let samples = color.samples();
        if row.data().len() != w as usize * samples {
            return None;
        }
        if let Some(full) = &mut canvas {
            for sample in row.data().chunks_exact(samples) {
                append(&mut full.pixels, sample);
            }
        }
        // Nearest pixel centres, preserving aspect ratio without upscaling.
        if let Some(small) = &mut thumb
            && y == (2 * next + 1) * h / (2 * small.height)
        {
            for x in 0..small.width {
                let src = (2 * x + 1) * w / (2 * small.width);
                let offset = src as usize * samples;
                append(&mut small.pixels, row.data().get(offset..offset + samples)?);
            }
            next += 1;
        }
    }
    reader.finish().ok()?;
    drop(reader);
    if input.position() != bytes.len() as u64 || Instant::now() >= deadline {
        return None;
    }
    let mut previews = Vec::with_capacity(2);
    if let Some(small) = thumb
        && next == small.height
        && let Some(file) = small.stage(store, bytes, deadline)
    {
        previews.push(file);
    }
    if let Some(mut full) = canvas
        && annotate::render(
            &mut full.pixels,
            w,
            h,
            metadata.kind,
            &metadata.annotations,
            deadline,
        )
        .is_some()
        && let Some(file) = full.stage(store, bytes, deadline)
    {
        previews.push(file);
    }
    Some(previews)
}
