use super::super::media::{VideoBackend, VideoStartRequest};
use super::*;

#[test]
fn choices_are_normalized_and_reject_untrusted_ids_before_consent() {
    for (source, kind, id) in [
        (Source::Screen, "screen", "portal:screen"),
        (Source::Window, "window", "portal:window"),
    ] {
        let info = source.info(1, 1);
        assert_eq!(info.id, id);
        assert_eq!(info.kind, kind);
        assert!(info.preview_data_url.is_none());
        assert!(Source::parse(id).is_ok_and(|s| s == source));
    }
    for id in [
        "portal:screen:2",
        "window:7",
        "file:///tmp/test",
        "99",
        "",
        "portal:Screen",
    ] {
        assert!(Source::parse(id).is_err());
    }
    let recorder = Recorder::default();
    let mut request = VideoStartRequest {
        source_id: "portal:screen".into(),
        consent: false,
        max_duration_ms: None,
        width: None,
        height: None,
        fps: None,
    };
    assert_eq!(
        recorder.start(&request).unwrap_err().code,
        "consent_required"
    );
    request.consent = true;
    request.source_id = "portal:13".into();
    assert_eq!(recorder.start(&request).unwrap_err().code, "invalid_source");
    assert_eq!(recorder.stop().unwrap_err().code, "video_not_recording");
}

#[test]
fn cropped_png_contains_only_selected_pixels_and_forces_opaque_alpha() {
    let frame = Frame {
        width: 4,
        height: 2,
        pixels: [
            [9, 8, 7, 0].repeat(4),
            [4, 5, 6, 0].repeat(2),
            [2, 1, 3, 0].repeat(2),
        ]
        .concat(),
    };
    let capture = snapshot(
        Source::Screen,
        &SnapshotRequest {
            source_id: Some("portal:screen".into()),
            mode: "region".into(),
            region: Some(RectF::new(0.0, 0.5, 0.5, 0.5)),
        },
        frame,
    )
    .unwrap();
    capture.validate().unwrap();
    assert_eq!((capture.width, capture.height), (2, 1));
    let mut png = png::Decoder::new(std::io::Cursor::new(capture.bytes))
        .read_info()
        .unwrap();
    let mut bytes = vec![0; png.output_buffer_size().unwrap()];
    png.next_frame(&mut bytes).unwrap();
    assert_eq!(bytes, [6, 5, 4, 255].repeat(2));
}
