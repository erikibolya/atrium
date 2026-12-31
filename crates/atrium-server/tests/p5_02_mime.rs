//! P5-02 pure media sniff/header validation tests (no database): PNG/JPEG/WebP/MP4/WebM
//! magic-byte allowlists, natural dimension header checks, kind/MIME mismatches and caps.

use atrium_contracts::capture::CaptureKind;
use atrium_core::visual::VisualCaps;
use atrium_server::ErrorCode;
use atrium_server::artifacts::detect_mime;
use atrium_server::visual::media::{VisualConfig, detect_and_validate_media};

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend_from_slice(&13u32.to_be_bytes());
    bytes.extend_from_slice(b"IHDR");
    bytes.extend_from_slice(&width.to_be_bytes());
    bytes.extend_from_slice(&height.to_be_bytes());
    bytes.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
    bytes
}

fn jpeg(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xD8];
    bytes.extend_from_slice(&[0xFF, 0xE0, 0x00, 0x10]);
    bytes.extend_from_slice(&[0u8; 14]);
    bytes.extend_from_slice(&[0xFF, 0xC0, 0x00, 0x11, 0x08]);
    bytes.extend_from_slice(&u16::try_from(height).unwrap().to_be_bytes());
    bytes.extend_from_slice(&u16::try_from(width).unwrap().to_be_bytes());
    bytes.extend_from_slice(&[3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
    bytes
}

fn webp_vp8x(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = b"RIFF".to_vec();
    bytes.extend_from_slice(&30u32.to_le_bytes());
    bytes.extend_from_slice(b"WEBPVP8X");
    bytes.extend_from_slice(&10u32.to_le_bytes());
    bytes.extend_from_slice(&[0u8; 4]);
    let w = (width - 1).to_le_bytes();
    let h = (height - 1).to_le_bytes();
    bytes.extend_from_slice(&[w[0], w[1], w[2], h[0], h[1], h[2]]);
    bytes
}

#[test]
fn sniff_and_validate_images_and_videos() {
    let config = VisualConfig::default();
    let png_bytes = png(320, 200);
    assert_eq!(detect_mime(&png_bytes), Some("image/png"));
    let detected =
        detect_and_validate_media(CaptureKind::Screenshot, 320, 200, &png_bytes, &config)
            .expect("png ok");
    assert_eq!(detected.mime, "image/png");
    assert_eq!((detected.width, detected.height), (320, 200));

    let jpeg_bytes = jpeg(640, 480);
    assert_eq!(detect_mime(&jpeg_bytes), Some("image/jpeg"));
    let detected =
        detect_and_validate_media(CaptureKind::Screenshot, 640, 480, &jpeg_bytes, &config)
            .expect("jpeg ok");
    assert_eq!(detected.mime, "image/jpeg");
    assert_eq!((detected.width, detected.height), (640, 480));

    let webp_bytes = webp_vp8x(800, 600);
    assert_eq!(detect_mime(&webp_bytes), Some("image/webp"));
    let detected =
        detect_and_validate_media(CaptureKind::Screenshot, 800, 600, &webp_bytes, &config)
            .expect("webp ok");
    assert_eq!(detected.mime, "image/webp");
    assert_eq!((detected.width, detected.height), (800, 600));

    let mut mp4 = vec![0, 0, 0, 24];
    mp4.extend_from_slice(b"ftypmp42");
    mp4.extend_from_slice(&[0u8; 12]);
    assert_eq!(detect_mime(&mp4), Some("video/mp4"));
    let detected =
        detect_and_validate_media(CaptureKind::Video, 1280, 720, &mp4, &config).expect("mp4 ok");
    assert_eq!(detected.mime, "video/mp4");

    let mut webm = vec![0x1A, 0x45, 0xDF, 0xA3];
    webm.extend_from_slice(&[0u8; 12]);
    assert_eq!(detect_mime(&webm), Some("video/webm"));
    let detected =
        detect_and_validate_media(CaptureKind::Video, 1280, 720, &webm, &config).expect("webm ok");
    assert_eq!(detected.mime, "video/webm");
    // Trace capture may carry image media.
    assert!(detect_and_validate_media(CaptureKind::Trace, 320, 200, &png_bytes, &config).is_ok());

    // Kind/MIME mismatches -> 415.
    let error =
        detect_and_validate_media(CaptureKind::Video, 1280, 720, &png_bytes, &config).unwrap_err();
    assert_eq!(error.code(), ErrorCode::UnsupportedMediaType);
    let error =
        detect_and_validate_media(CaptureKind::Screenshot, 1280, 720, &mp4, &config).unwrap_err();
    assert_eq!(error.code(), ErrorCode::UnsupportedMediaType);
    let error =
        detect_and_validate_media(CaptureKind::Screenshot, 320, 200, b"plain text", &config)
            .unwrap_err();
    assert_eq!(error.code(), ErrorCode::UnsupportedMediaType);

    // Dimension mismatch -> 422.
    let error = detect_and_validate_media(CaptureKind::Screenshot, 400, 200, &png_bytes, &config)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::ValidationFailed);
    // Malformed headers -> 415.
    assert_eq!(
        detect_and_validate_media(
            CaptureKind::Screenshot,
            320,
            200,
            b"\x89PNG\r\n\x1a\nshort",
            &config
        )
        .unwrap_err()
        .code(),
        ErrorCode::UnsupportedMediaType
    );
    assert_eq!(
        detect_and_validate_media(CaptureKind::Screenshot, 320, 200, &jpeg_bytes[..8], &config)
            .unwrap_err()
            .code(),
        ErrorCode::UnsupportedMediaType
    );

    // Configured caps: oversize media -> 413; dimension/pixel caps -> 422.
    let small = VisualConfig {
        caps: VisualCaps {
            max_image_bytes: 64,
            max_dimension: 256,
            max_pixels: 50_000,
            ..VisualCaps::default()
        },
        ..VisualConfig::default()
    };
    let big = {
        let mut data = png(320, 200);
        data.resize(10_000, 0);
        data
    };
    assert_eq!(
        detect_and_validate_media(CaptureKind::Screenshot, 320, 200, &big, &small)
            .unwrap_err()
            .code(),
        ErrorCode::PayloadTooLarge
    );
    let small_png = png(320, 200);
    assert_eq!(
        detect_and_validate_media(CaptureKind::Screenshot, 320, 200, &small_png, &small)
            .unwrap_err()
            .code(),
        ErrorCode::ValidationFailed
    );
}

#[test]
fn jpeg_dimensions_may_follow_many_segments_but_truncated_frames_are_rejected() {
    let mut bytes = vec![0xff, 0xd8];
    for _ in 0..8 {
        bytes.extend([0xff, 0xe1, 0xff, 0xff]);
        // Embedded marker bytes inside an APP segment are data.
        bytes.resize(bytes.len() + 65533, 0xff);
    }
    bytes.extend_from_slice(&jpeg(640, 480)[2..]);
    let config = VisualConfig::default();
    let check =
        |data: &[u8]| detect_and_validate_media(CaptureKind::Screenshot, 640, 480, data, &config);
    check(&bytes).unwrap();
    assert_eq!(
        check(&bytes[..bytes.len() - 1]).unwrap_err().code(),
        ErrorCode::UnsupportedMediaType
    );
    assert_eq!(
        check(&bytes[..8192]).unwrap_err().code(),
        ErrorCode::UnsupportedMediaType
    );
    bytes[4..6].copy_from_slice(&[0, 1]);
    assert_eq!(
        check(&bytes).unwrap_err().code(),
        ErrorCode::UnsupportedMediaType
    );
}

#[test]
fn incomplete_mp4_metadata_cannot_supply_a_duration_or_geometry() {
    let config = VisualConfig::default();
    // A movie header alone is not evidence of a video track.
    let mut bytes = b"\0\0\0\x10ftypmp42\0\0\0\0\0\0\0\x74moov\0\0\0\x6cmvhd".to_vec();
    let mut header = [0; 100];
    header[12..16].copy_from_slice(&1000_u32.to_be_bytes());
    header[16..20].copy_from_slice(&9_000_000_u32.to_be_bytes());
    bytes.extend(header);
    let check =
        |data: &[u8]| detect_and_validate_media(CaptureKind::Video, 320, 180, data, &config);
    check(&bytes).unwrap();
    bytes.extend(b"\0\0\0\x01mdat");
    bytes.extend(u64::MAX.to_be_bytes());
    check(&bytes).unwrap();
}
