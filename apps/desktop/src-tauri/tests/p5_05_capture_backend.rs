//! Native capture backend tests: pure image/PNG encoding, DPI/region planning and (on Windows)
//! the real capture backend wired to an injectable fake driver plus hotkey accelerator mapping.

use std::sync::{Arc, Mutex};

use atrium_desktop_lib::capture::error::{CaptureCommandError, CaptureResult};
use atrium_desktop_lib::capture::geometry::RectF;
use atrium_desktop_lib::capture::image::{
    bgra_to_rgba, crop_bgra, encode_png_bgra, encode_thumbnail_bgra, resize_bgra,
    thumbnail_dimensions, validate_dimensions,
};
use atrium_desktop_lib::capture::limits::{
    MAX_THUMBNAIL_BYTES, MAX_THUMBNAIL_HEIGHT, MAX_THUMBNAIL_WIDTH,
};
use atrium_desktop_lib::capture::media::CaptureSourceInfo;
use atrium_desktop_lib::capture::media::SnapshotRequest;
use atrium_desktop_lib::capture::plan::{build_plan, PixelRect};

fn decode_png(bytes: &[u8]) -> (u32, u32, Vec<u8>) {
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = decoder.read_info().expect("png header");
    let mut buffer = vec![0u8; reader.output_buffer_size().expect("png buffer size")];
    let info = reader.next_frame(&mut buffer).expect("png frame");
    assert_eq!(info.color_type, png::ColorType::Rgba);
    assert_eq!(info.bit_depth, png::BitDepth::Eight);
    buffer.truncate(info.buffer_size());
    (info.width, info.height, buffer)
}

#[test]
fn image_helpers_convert_crop_and_encode_png_with_bounds() {
    let bgra = [
        1u8, 2, 3, 0, // top-left
        4, 5, 6, 0, // top-right
        7, 8, 9, 0, // bottom-left
        10, 11, 12, 0, // bottom-right
    ];
    let rgba = bgra_to_rgba(2, 2, &bgra).unwrap();
    assert_eq!(
        rgba,
        vec![3, 2, 1, 255, 6, 5, 4, 255, 9, 8, 7, 255, 12, 11, 10, 255]
    );
    let cropped = crop_bgra(2, 2, &bgra, 1, 0, 1, 2).unwrap();
    assert_eq!(cropped, vec![4, 5, 6, 0, 10, 11, 12, 0]);

    let png = encode_png_bgra(2, 2, &bgra).unwrap();
    assert!(png.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]));
    let (width, height, decoded) = decode_png(&png);
    assert_eq!((width, height), (2, 2));
    assert_eq!(decoded, rgba);

    assert_eq!(
        validate_dimensions(0, 1).unwrap_err().code,
        "invalid_capture"
    );
    assert_eq!(
        validate_dimensions(16_384, 16_384).unwrap_err().code,
        "capture_too_large"
    );
    assert_eq!(
        bgra_to_rgba(2, 2, &bgra[..8]).unwrap_err().code,
        "capture_failed"
    );
    assert_eq!(
        crop_bgra(2, 2, &bgra, 2, 0, 1, 1).unwrap_err().code,
        "capture_failed"
    );
    assert_eq!(
        encode_png_bgra(1, 1, &[1, 2, 3]).unwrap_err().code,
        "capture_failed"
    );
}

#[test]
fn image_helpers_scale_bounded_thumbnails_and_reject_bad_buffers() {
    assert_eq!(thumbnail_dimensions(1920, 1080).unwrap(), (480, 270));
    assert_eq!(thumbnail_dimensions(1000, 500).unwrap(), (480, 240));
    assert_eq!(thumbnail_dimensions(100, 50).unwrap(), (100, 50));
    assert_eq!(
        thumbnail_dimensions(0, 10).unwrap_err().code,
        "invalid_capture"
    );

    let width = 1000u32;
    let height = 500u32;
    let mut bgra = vec![0u8; (width * height * 4) as usize];
    // Mark the top-left pixel so nearest-neighbor scaling is observable.
    bgra[0] = 11;
    bgra[1] = 22;
    bgra[2] = 33;
    let (target_width, target_height, png) =
        encode_thumbnail_bgra(width, height, &bgra).unwrap();
    assert_eq!((target_width, target_height), (480, 240));
    assert!(png.len() as u64 <= MAX_THUMBNAIL_BYTES);
    let (decoded_width, decoded_height, pixels) = decode_png(&png);
    assert_eq!((decoded_width, decoded_height), (480, 240));
    assert_eq!(&pixels[0..4], &[33, 22, 11, 255]);

    assert_eq!(
        resize_bgra(width, height, &bgra[..16], target_width, target_height)
            .unwrap_err()
            .code,
        "capture_failed"
    );
    assert_eq!(
        resize_bgra(
            width,
            height,
            &bgra,
            MAX_THUMBNAIL_WIDTH + 1,
            MAX_THUMBNAIL_HEIGHT
        )
        .unwrap_err()
        .code,
        "capture_too_large"
    );
    assert_eq!(
        encode_thumbnail_bgra(2, 2, &[1, 2, 3]).unwrap_err().code,
        "capture_failed"
    );
}

fn plan_sources() -> Vec<CaptureSourceInfo> {
    vec![
        CaptureSourceInfo {
            id: "screen:0".to_string(),
            kind: "screen".to_string(),
            title: "Display 1".to_string(),
            bounds: RectF::new(-1920.0, 0.0, 1920.0, 1080.0),
            scale_factor: 1.5,
            primary: false,
            preview_data_url: None,
        },
        CaptureSourceInfo {
            id: "screen:1".to_string(),
            kind: "screen".to_string(),
            title: "Display 2".to_string(),
            bounds: RectF::new(0.0, 0.0, 1920.0, 1080.0),
            scale_factor: 1.0,
            primary: true,
            preview_data_url: None,
        },
        CaptureSourceInfo {
            id: "window:1a".to_string(),
            kind: "window".to_string(),
            title: "Editor".to_string(),
            bounds: RectF::new(100.0, 50.0, 800.0, 600.0),
            scale_factor: 1.0,
            primary: false,
            preview_data_url: None,
        },
    ]
}

fn request(mode: &str, source_id: Option<&str>, region: Option<RectF>) -> SnapshotRequest {
    SnapshotRequest {
        mode: mode.to_string(),
        source_id: source_id.map(str::to_string),
        region,
    }
}

#[test]
fn capture_plan_maps_monitors_regions_and_windows_in_physical_pixels() {
    let sources = plan_sources();

    let primary = build_plan(&request("screen", None, None), &sources).unwrap();
    assert_eq!(primary.source.id, "screen:1");
    assert_eq!(
        primary.target,
        PixelRect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080
        }
    );
    assert_eq!(
        (primary.logical_width, primary.logical_height),
        (1920, 1080)
    );
    assert_eq!((primary.width, primary.height), (1920, 1080));
    assert_eq!(primary.crop, None);

    let scaled = build_plan(&request("screen", Some("screen:0"), None), &sources).unwrap();
    assert_eq!(
        scaled.target,
        PixelRect {
            x: -2880,
            y: 0,
            width: 2880,
            height: 1620
        }
    );
    assert_eq!((scaled.logical_width, scaled.logical_height), (1920, 1080));
    assert_eq!(scaled.scale_factor, 1.5);

    let region = build_plan(
        &request(
            "region",
            Some("screen:0"),
            Some(RectF::new(0.5, 0.5, 0.5, 0.5)),
        ),
        &sources,
    )
    .unwrap();
    assert_eq!(
        region.target,
        PixelRect {
            x: -1440,
            y: 810,
            width: 1440,
            height: 810
        }
    );
    assert_eq!((region.logical_width, region.logical_height), (960, 540));
    assert_eq!((region.width, region.height), (1440, 810));

    let window = build_plan(&request("window", Some("window:1a"), None), &sources).unwrap();
    assert_eq!(
        window.target,
        PixelRect {
            x: 100,
            y: 50,
            width: 800,
            height: 600
        }
    );
    assert_eq!(window.crop, None);

    let window_region = build_plan(
        &request(
            "window",
            Some("window:1a"),
            Some(RectF::new(0.25, 0.25, 0.5, 0.5)),
        ),
        &sources,
    )
    .unwrap();
    assert_eq!(
        window_region.target,
        PixelRect {
            x: 100,
            y: 50,
            width: 800,
            height: 600
        }
    );
    assert_eq!(
        window_region.crop,
        Some(PixelRect {
            x: 200,
            y: 150,
            width: 400,
            height: 300
        })
    );
    assert_eq!((window_region.width, window_region.height), (400, 300));
    assert_eq!(
        (window_region.logical_width, window_region.logical_height),
        (400, 300)
    );

    assert_eq!(
        build_plan(&request("screen", Some("window:1a"), None), &sources)
            .unwrap_err()
            .code,
        "invalid_source"
    );
    assert_eq!(
        build_plan(&request("window", Some("screen:1"), None), &sources)
            .unwrap_err()
            .code,
        "invalid_source"
    );
    assert_eq!(
        build_plan(&request("screen", Some("screen:missing"), None), &sources)
            .unwrap_err()
            .code,
        "invalid_source"
    );
}

#[cfg(windows)]
mod windows_backend {
    use super::*;
    use atrium_desktop_lib::capture::hotkey::{validate_hotkey, HotkeyRegistrar};
    use atrium_desktop_lib::capture::media::{CaptureBackend, SnapshotRequest};
    use atrium_desktop_lib::capture::windows::{
        accelerator_to_win32, RawBitmap, WindowsCaptureBackend, WindowsCaptureDriver,
        WindowsHotkeyRegistrar,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, VK_SNAPSHOT, VK_SPACE,
    };

    #[derive(Default)]
    struct FakeState {
        rects: Vec<PixelRect>,
        windows: Vec<String>,
        fail: bool,
        bad_dimensions: bool,
    }

    struct FakeDriver {
        sources: Vec<CaptureSourceInfo>,
        state: Arc<Mutex<FakeState>>,
    }

    impl FakeDriver {
        fn new(state: Arc<Mutex<FakeState>>) -> Self {
            Self {
                sources: vec![
                    CaptureSourceInfo {
                        id: "screen:0".to_string(),
                        kind: "screen".to_string(),
                        title: "Display 1".to_string(),
                        bounds: RectF::new(0.0, 0.0, 100.0, 50.0),
                        scale_factor: 2.0,
                        primary: true,
                        preview_data_url: None,
                    },
                    CaptureSourceInfo {
                        id: "window:1a".to_string(),
                        kind: "window".to_string(),
                        title: "Editor".to_string(),
                        bounds: RectF::new(0.0, 0.0, 40.0, 20.0),
                        scale_factor: 1.0,
                        primary: false,
                        preview_data_url: None,
                    },
                ],
                state,
            }
        }

        fn bitmap(&self, width: u32, height: u32) -> CaptureResult<RawBitmap> {
            let state = self.state.lock().unwrap();
            if state.fail {
                return Err(CaptureCommandError::new(
                    "capture_failed",
                    "Screen capture failed.",
                ));
            }
            if state.bad_dimensions {
                return Ok(RawBitmap {
                    width: width + 1,
                    height,
                    bgra: vec![0u8; ((width + 1) * height * 4) as usize],
                });
            }
            drop(state);
            let mut bgra = Vec::with_capacity((width * height * 4) as usize);
            for y in 0..height {
                for x in 0..width {
                    bgra.extend_from_slice(&[x as u8, y as u8, 7, 0]);
                }
            }
            Ok(RawBitmap {
                width,
                height,
                bgra,
            })
        }
    }

    impl WindowsCaptureDriver for FakeDriver {
        fn backend_name(&self) -> &str {
            "fake-gdi"
        }

        fn list_sources(&self) -> CaptureResult<Vec<CaptureSourceInfo>> {
            Ok(self.sources.clone())
        }

        fn capture_rect(&self, rect: PixelRect) -> CaptureResult<RawBitmap> {
            self.state.lock().unwrap().rects.push(rect);
            self.bitmap(rect.width, rect.height)
        }

        fn capture_window(
            &self,
            source: &CaptureSourceInfo,
            full_rect: PixelRect,
        ) -> CaptureResult<RawBitmap> {
            self.state.lock().unwrap().windows.push(source.id.clone());
            self.bitmap(full_rect.width, full_rect.height)
        }
    }

    fn snapshot(mode: &str, source_id: &str, region: Option<RectF>) -> SnapshotRequest {
        SnapshotRequest {
            mode: mode.to_string(),
            source_id: Some(source_id.to_string()),
            region,
        }
    }

    #[test]
    fn fake_driver_exercises_screen_region_and_window_capture_to_png() {
        let state = Arc::new(Mutex::new(FakeState::default()));
        let backend = WindowsCaptureBackend::with_driver(FakeDriver::new(Arc::clone(&state)));
        let caps = backend.capabilities();
        assert!(caps.screenshots && caps.regions && caps.windows);
        assert!(!caps.video.available);
        assert_eq!(caps.backend, "fake-gdi");
        assert_eq!(caps.unavailable_reason, None);
        assert_eq!(backend.list_sources().unwrap().len(), 2);

        let screen = backend
            .capture_snapshot(&snapshot("screen", "screen:0", None))
            .unwrap();
        assert_eq!((screen.width, screen.height), (200, 100));
        assert_eq!((screen.logical_width, screen.logical_height), (100, 50));
        assert_eq!(screen.scale_factor, 2.0);
        assert_eq!(screen.mode, "screen");
        assert_eq!(screen.source_id.as_deref(), Some("screen:0"));
        assert_eq!(screen.source_name, "Display 1");
        let (width, height, pixels) = decode_png(&screen.bytes);
        assert_eq!((width, height), (200, 100));
        assert_eq!(&pixels[0..4], &[7, 0, 0, 255]);
        assert_eq!(
            state.lock().unwrap().rects,
            vec![PixelRect {
                x: 0,
                y: 0,
                width: 200,
                height: 100
            }]
        );

        let region = backend
            .capture_snapshot(&snapshot(
                "region",
                "screen:0",
                Some(RectF::new(0.5, 0.5, 0.5, 0.5)),
            ))
            .unwrap();
        assert_eq!((region.width, region.height), (100, 50));
        assert_eq!((region.logical_width, region.logical_height), (50, 25));
        let (_, _, pixels) = decode_png(&region.bytes);
        // The driver captures the requested physical sub-rect directly (bitmap-local origin is
        // 0,0); its recorded rect above proves the normalized region mapped to (100, 50).
        assert_eq!(&pixels[0..4], &[7, 0, 0, 255]);
        assert_eq!(
            state.lock().unwrap().rects[1],
            PixelRect {
                x: 100,
                y: 50,
                width: 100,
                height: 50
            }
        );

        let window = backend
            .capture_snapshot(&snapshot("window", "window:1a", None))
            .unwrap();
        assert_eq!((window.width, window.height), (40, 20));
        assert_eq!(window.mode, "window");
        assert_eq!(state.lock().unwrap().windows, vec!["window:1a"]);
        let (_, _, pixels) = decode_png(&window.bytes);
        assert_eq!(&pixels[0..4], &[7, 0, 0, 255]);

        let window_region = backend
            .capture_snapshot(&snapshot(
                "window",
                "window:1a",
                Some(RectF::new(0.25, 0.25, 0.5, 0.5)),
            ))
            .unwrap();
        assert_eq!((window_region.width, window_region.height), (20, 10));
        let (width, height, pixels) = decode_png(&window_region.bytes);
        assert_eq!((width, height), (20, 10));
        // Relative crop starts at window pixel (10, 5).
        assert_eq!(&pixels[0..4], &[7, 5, 10, 255]);
    }

    #[test]
    fn fake_driver_captures_bounded_thumbnails_for_screen_and_window() {
        use atrium_desktop_lib::capture::media::ThumbnailRequest;

        let state = Arc::new(Mutex::new(FakeState::default()));
        let backend = WindowsCaptureBackend::with_driver(FakeDriver::new(Arc::clone(&state)));
        let screen = backend
            .capture_thumbnail(&ThumbnailRequest {
                source_id: "screen:0".to_string(),
            })
            .unwrap();
        assert_eq!(screen.source_id, "screen:0");
        assert_eq!(screen.source_name, "Display 1");
        assert_eq!(screen.kind, "screen");
        assert!(screen.width > 0 && screen.width <= MAX_THUMBNAIL_WIDTH);
        assert!(screen.height > 0 && screen.height <= MAX_THUMBNAIL_HEIGHT);
        let (width, height, _) = decode_png(&screen.bytes);
        assert_eq!((width, height), (screen.width, screen.height));
        assert_eq!(
            state.lock().unwrap().rects,
            vec![PixelRect {
                x: 0,
                y: 0,
                width: 200,
                height: 100
            }]
        );

        let window = backend
            .capture_thumbnail(&ThumbnailRequest {
                source_id: "window:1a".to_string(),
            })
            .unwrap();
        assert_eq!(window.source_id, "window:1a");
        assert_eq!(window.kind, "window");
        assert_eq!((window.width, window.height), (40, 20));
        assert_eq!(state.lock().unwrap().windows, vec!["window:1a"]);

        assert_eq!(
            backend
                .capture_thumbnail(&ThumbnailRequest {
                    source_id: "window:missing".to_string(),
                })
                .unwrap_err()
                .code,
            "invalid_source"
        );
    }

    #[test]
    fn fake_driver_errors_are_typed_and_bounded() {
        let state = Arc::new(Mutex::new(FakeState::default()));
        let backend = WindowsCaptureBackend::with_driver(FakeDriver::new(Arc::clone(&state)));
        assert_eq!(
            backend
                .capture_snapshot(&snapshot("screen", "screen:missing", None))
                .unwrap_err()
                .code,
            "invalid_source"
        );
        assert!(state.lock().unwrap().rects.is_empty());

        state.lock().unwrap().fail = true;
        let error = backend
            .capture_snapshot(&snapshot("screen", "screen:0", None))
            .unwrap_err();
        assert_eq!(error.code, "capture_failed");
        assert_eq!(error.message, "Screen capture failed.");

        state.lock().unwrap().fail = false;
        state.lock().unwrap().bad_dimensions = true;
        let error = backend
            .capture_snapshot(&snapshot("window", "window:1a", None))
            .unwrap_err();
        assert_eq!(error.code, "capture_failed");
        assert_eq!(error.message, "Capture returned unexpected dimensions.");
    }

    #[test]
    fn hotkey_mapping_and_windows_registrar_are_typed() {
        let (modifiers, vk) = accelerator_to_win32("Ctrl+Shift+4").unwrap();
        assert_eq!(modifiers, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT);
        assert_eq!(vk, u32::from(b'4'));

        let (modifiers, vk) = accelerator_to_win32("PrintScreen").unwrap();
        assert_eq!(modifiers, MOD_NOREPEAT);
        assert_eq!(vk, u32::from(VK_SNAPSHOT));

        let (modifiers, vk) = accelerator_to_win32("Alt+F12").unwrap();
        assert_eq!(modifiers, MOD_ALT | MOD_NOREPEAT);
        assert_eq!(
            vk,
            u32::from(windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_F12)
        );

        let (modifiers, vk) = accelerator_to_win32("Super+Space").unwrap();
        assert_eq!(modifiers, MOD_WIN | MOD_NOREPEAT);
        assert_eq!(vk, u32::from(VK_SPACE));

        assert_eq!(
            accelerator_to_win32("Ctrl+Shift+../x").unwrap_err().code,
            "invalid_hotkey"
        );
        assert_eq!(validate_hotkey("Ctrl+Shift+4").unwrap(), "Ctrl+Shift+4");

        let registrar = WindowsHotkeyRegistrar::new();
        assert_eq!(registrar.backend_name(), "windows");
        assert!(registrar.supported());
        // Invalid accelerators fail validation on the registrar without touching the OS.
        assert_eq!(
            registrar.register("Ctrl+Shift+../x").unwrap_err().code,
            "invalid_hotkey"
        );
        assert!(registrar.unregister("Ctrl+Shift+4").is_ok());
    }
}
