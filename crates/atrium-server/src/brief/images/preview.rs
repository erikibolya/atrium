//! Some canvases encode a small screenshot and its thumbnail identically.
//! A second reference to the same content-addressed blob cannot survive its loss.

use std::io::BufReader;

use tokio::sync::Semaphore;

use super::{ApiError, ApiResult, StagedUpload, append_chunk, field_issue, storage_failure};
use crate::artifacts::{ArtifactStore, content_sha256};

const MAX_PIXELS: u64 = 4 * 1024 * 1024;
static ENCODERS: Semaphore = Semaphore::const_new(2);

fn invalid_preview() -> ApiError {
    field_issue(
        "/preview",
        "invalid_media",
        "Provide a distinct preview or a valid static PNG of at most 4 megapixels.",
    )
}

fn encode(staged: &StagedUpload) -> ApiResult<Vec<u8>> {
    let file =
        std::fs::File::open(staged.path()).map_err(|error| storage_failure(&error.into()))?;
    let mut decoder = png::Decoder::new(BufReader::new(file));
    decoder.set_limits(png::Limits {
        bytes: 16 * 1024 * 1024,
    });
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let info = decoder.read_header_info().map_err(|_| invalid_preview())?;
    if u64::from(info.width) * u64::from(info.height) > MAX_PIXELS {
        return Err(invalid_preview());
    }
    let mut reader = decoder.read_info().map_err(|_| invalid_preview())?;
    if reader.info().is_animated() {
        return Err(invalid_preview());
    }
    let size = reader.output_buffer_size().ok_or_else(invalid_preview)?;
    let mut pixels = vec![0; size];
    let frame = reader
        .next_frame(&mut pixels)
        .map_err(|_| invalid_preview())?;
    reader.finish().map_err(|_| invalid_preview())?;
    // Keep pixel dimensions and alpha, stripping source metadata. A PNG already
    // produced by this encoder needs a different encoding even at 1 × 1.
    let write = |mark: bool| -> Result<Vec<u8>, png::EncodingError> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, frame.width, frame.height);
        encoder.set_color(frame.color_type);
        encoder.set_depth(frame.bit_depth);
        encoder.set_compression(png::Compression::Fast);
        if mark {
            encoder.add_text_chunk("Title".into(), "Preview".into())?;
        }
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&pixels[..frame.buffer_size()])?;
        writer.finish()?;
        Ok(bytes)
    };
    let bytes = write(false).map_err(|_| ApiError::internal_error())?;
    if content_sha256(&bytes) == staged.content_hash() {
        write(true).map_err(|_| ApiError::internal_error())
    } else {
        Ok(bytes)
    }
}

pub(super) async fn independent_png(
    store: ArtifactStore,
    staged: StagedUpload,
) -> ApiResult<StagedUpload> {
    let permit = ENCODERS
        .acquire()
        .await
        .map_err(|_| ApiError::internal_error())?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let bytes = encode(&staged)?;
        let mut preview = store
            .stage_upload()
            .map_err(|error| storage_failure(&error))?;
        append_chunk(
            &mut preview,
            &bytes,
            store.config().effective_max_bytes("image/png"),
        )?;
        preview.finish().map_err(|error| storage_failure(&error))?;
        if preview.content_hash() == staged.content_hash() {
            return Err(ApiError::internal_error());
        }
        Ok(preview)
    })
    .await
    .map_err(|_| ApiError::internal_error())?
}
