//! P5-05 Rust capture engine tests: geometry/DPI, hotkey manager, fail-closed backends,
//! bounded video session, draft store security (redaction/path containment/bounds), multipart
//! upload and token-free authenticated transport errors.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use atrium_desktop_lib::auth::{
    CredentialBackend, MemoryCredentialBackend, Profile, StoredCredential,
};
use atrium_desktop_lib::capture::base64;
use atrium_desktop_lib::capture::drafts::{validate_draft_id, DraftLimits, DraftStore};
use atrium_desktop_lib::capture::error::{CaptureCommandError, CaptureResult};
use atrium_desktop_lib::capture::geometry::{
    clamp_rect_to_bounds, logical_to_physical_rect, monitor_at_point, normalized_region_to_logical,
    normalized_region_to_physical, physical_to_logical_rect, primary_monitor_index, rect_contains,
    validate_normalized_region, validate_scale_factor, MonitorInfo, RectF,
};
use atrium_desktop_lib::capture::hotkey::{
    validate_hotkey, HotkeyManager, HotkeyRegistrar, UnavailableHotkeyRegistrar,
};
use atrium_desktop_lib::capture::limits::{MAX_THUMBNAIL_HEIGHT, MAX_THUMBNAIL_WIDTH};
use atrium_desktop_lib::capture::media::{
    validate_snapshot_request, validate_source_id, validate_thumbnail_request, CaptureBackend,
    CaptureCapabilities, CaptureSourceInfo, CapturedImage, CapturedThumbnail, CapturedVideo,
    SnapshotRequest, SystemCaptureBackend, ThumbnailRequest, UnavailableVideoBackend, VideoBackend,
    VideoCapabilities, VideoStartRequest,
};
use atrium_desktop_lib::capture::redaction::{redact_json_value, redact_text, REDACTED};
use atrium_desktop_lib::capture::state::CaptureState;
use atrium_desktop_lib::capture::upload::{
    build_multipart, build_upload_envelope, validate_idempotency_key, MultipartPart, UploadRequest,
};
use atrium_desktop_lib::capture::{format_unix_ms_rfc3339, unix_ms_now};
use atrium_desktop_lib::BackendState;
use serde_json::{json, Value};
use tauri::test::{
    get_ipc_response, mock_builder, mock_context, noop_assets, MockRuntime, INVOKE_KEY,
};
use tauri::{
    ipc::CallbackFn, webview::InvokeRequest, Manager, WebviewWindow, WebviewWindowBuilder,
};
use uuid::Uuid;

#[path = "p5_05_capture/accounts.rs"]
mod accounts;

const PROJECT_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00";
const TASK_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e44";
const CAPTURE_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e30";

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "atrium-capture-test-{name}-{}-{}",
        std::process::id(),
        Uuid::new_v4().simple()
    ));
    private_directory(&dir);
    // Model an existing user-owned profile even on elevated Windows runners
    // whose default owner for new objects may be Administrators.
    #[cfg(windows)]
    private_directory(&dir.join("capture"));
    dir
}

fn private_directory(path: &std::path::Path) {
    #[cfg(windows)]
    atrium_windows_capture::privacy::create_directory(path).unwrap();
    #[cfg(not(windows))]
    {
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(path).unwrap();
    }
}

fn private_write(path: &std::path::Path, bytes: &[u8]) {
    use std::io::Write;
    #[cfg(windows)]
    let mut file = atrium_windows_capture::privacy::create_file(path).unwrap();
    #[cfg(not(windows))]
    let mut file = {
        let mut options = std::fs::OpenOptions::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options.create_new(true).write(true).open(path).unwrap()
    };
    file.write_all(bytes).unwrap();
}

fn new_draft_id() -> String {
    let mut bytes = *Uuid::new_v4().as_bytes();
    bytes[6] = (bytes[6] & 0x0f) | 0x70;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Uuid::from_bytes(bytes).to_string()
}

fn tiny_png() -> Vec<u8> {
    let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    bytes.extend_from_slice(b"\x00\x00\x00\rIHDR");
    bytes
}

fn tiny_webm() -> Vec<u8> {
    let mut bytes = vec![0x1a, 0x45, 0xdf, 0xa3];
    bytes.extend_from_slice(b"webm-test-bytes");
    bytes
}

fn png_data_url(bytes: &[u8]) -> String {
    format!("data:image/png;base64,{}", base64::encode(bytes))
}

fn draft_value(draft_id: &str, png: &[u8]) -> Value {
    json!({
        "schema_version": 1,
        "draft_id": draft_id,
        "created_at": "2026-12-16T10:00:00.000Z",
        "updated_at": "2026-12-16T10:00:00.000Z",
        "kind": "screenshot",
        "source": "desktop",
        "project_id": PROJECT_ID,
        "task_id": null,
        "url": "https://user:secret@example.test/checkout?token=querysecret&x=1",
        "page_title": "Checkout atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz",
        "viewport": { "width": 800, "height": 600, "device_scale_factor": 1.25, "scroll_x": 0, "scroll_y": 0 },
        "media": { "mime": "image/png", "size_bytes": png.len(), "width": 800, "height": 600, "duration_ms": null, "fps": null, "frame_count": null },
        "annotations": [
            {
                "id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
                "type": "rectangle",
                "x": 0.1, "y": 0.2, "width": 0.3, "height": 0.4,
                "style": { "color": "#f43f5e", "stroke_width": 0.003, "opacity": 1 },
                "note": "password=hunter2 Bearer supersecrettoken"
            }
        ],
        "summary": "Authorization: Bearer abcdef123456 and token=summarysecret",
        "capture_mode": "screen",
        "capture_source_id": "screen-1",
        "capture_source_name": "Display 1",
        "media_data_url": png_data_url(png),
        "trace_json": "{\"version\":1,\"console\":[],\"network\":[{\"url\":\"https://example.test/?token=tracesecret\",\"headers\":[{\"name\":\"Authorization\",\"value\":\"Bearer tracesecrettoken\"}]}],\"actions\":[]}",
        "upload_state": "queued",
        "idempotency_key": format!("desktop-capture:{draft_id}"),
        "retry_count": 1,
        "next_attempt_at": "2026-12-16T10:01:00.000Z",
        "last_error": null,
        "receipt": null
    })
}

fn valid_metadata() -> Value {
    json!({
        "schema_version": 1,
        "kind": "screenshot",
        "source": "desktop",
        "page_title": "Display 1",
        "viewport": { "width": 800, "height": 600, "device_scale_factor": 1.25, "scroll_x": 0, "scroll_y": 0 },
        "media": { "width": 800, "height": 600 },
        "annotations": [],
        "summary": "token=metadatasecret",
        "source_client": "desktop"
    })
}

fn valid_upload_request() -> UploadRequest {
    let png = tiny_png();
    let trace = br#"{"version":1,"console":[],"network":[{"url":"https://example.test/?token=tracesecret","headers":[{"name":"Cookie","value":"atrium_session=supersecret"}]}],"actions":[]}"#;
    UploadRequest {
        project_id: PROJECT_ID.to_string(),
        task_id: None,
        idempotency_key: "desktop-capture:0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e30".to_string(),
        metadata: valid_metadata(),
        media_base64: base64::encode(&png),
        media_mime: "image/png".to_string(),
        media_filename: Some("capture.png".to_string()),
        trace_base64: Some(base64::encode(trace)),
        trace_mime: Some("application/json".to_string()),
        trace_filename: Some("trace.json".to_string()),
    }
}

fn source_fixture() -> CaptureSourceInfo {
    CaptureSourceInfo {
        id: "screen-1".to_string(),
        kind: "screen".to_string(),
        title: "Display 1".to_string(),
        bounds: RectF::new(-1920.0, 0.0, 1920.0, 1080.0),
        scale_factor: 1.5,
        primary: true,
        preview_data_url: None,
    }
}

struct FakeCaptureBackend {
    preview_thread: Mutex<Option<std::thread::ThreadId>>,
    fail_sources: bool,
    invalid_source: bool,
    bad_image: bool,
    wrong_mode: bool,
    wrong_source: bool,
    bad_thumbnail: bool,
    oversized_thumbnail: bool,
    mismatched_thumbnail: bool,
}

impl FakeCaptureBackend {
    fn ok() -> Self {
        Self {
            preview_thread: Mutex::default(),
            fail_sources: false,
            invalid_source: false,
            bad_image: false,
            wrong_mode: false,
            wrong_source: false,
            bad_thumbnail: false,
            oversized_thumbnail: false,
            mismatched_thumbnail: false,
        }
    }
}

impl CaptureBackend for FakeCaptureBackend {
    fn backend_name(&self) -> &str {
        "fake"
    }

    fn platform(&self) -> &str {
        "test"
    }

    fn capabilities(&self) -> CaptureCapabilities {
        CaptureCapabilities {
            screenshots: true,
            regions: true,
            windows: true,
            video: atrium_desktop_lib::capture::media::video_capabilities_unavailable(),
            backend: "fake".to_string(),
            platform: "test".to_string(),
            unavailable_reason: None,
        }
    }

    fn list_sources(&self) -> CaptureResult<Vec<CaptureSourceInfo>> {
        if self.fail_sources {
            return Err(CaptureCommandError::new(
                "capture_backend_unavailable",
                "unavailable",
            ));
        }
        let mut source = source_fixture();
        if self.invalid_source {
            source.id = "../escape".to_string();
        }
        Ok(vec![source])
    }

    fn capture_snapshot(&self, request: &SnapshotRequest) -> CaptureResult<CapturedImage> {
        let bytes = if self.bad_image {
            b"not-a-png".to_vec()
        } else {
            tiny_png()
        };
        Ok(CapturedImage {
            mime: "image/png".to_string(),
            bytes,
            width: 1280,
            height: 720,
            logical_width: 800,
            logical_height: 600,
            scale_factor: 1.25,
            mode: if self.wrong_mode {
                "screen".to_owned()
            } else {
                request.mode.clone()
            },
            source_id: if self.wrong_source {
                Some("other".to_owned())
            } else {
                request.source_id.clone()
            },
            source_name: "Display 1".to_string(),
        })
    }

    fn capture_thumbnail(&self, request: &ThumbnailRequest) -> CaptureResult<CapturedThumbnail> {
        *self.preview_thread.lock().unwrap() = Some(std::thread::current().id());
        let bytes = if self.bad_thumbnail {
            b"not-a-png".to_vec()
        } else {
            tiny_png()
        };
        let (width, height) = if self.oversized_thumbnail {
            (MAX_THUMBNAIL_WIDTH + 1, MAX_THUMBNAIL_HEIGHT)
        } else {
            (320, 180)
        };
        let source_id = if self.mismatched_thumbnail {
            "screen-other".to_string()
        } else {
            request.source_id.clone()
        };
        Ok(CapturedThumbnail {
            mime: "image/png".to_string(),
            bytes,
            width,
            height,
            source_id,
            source_name: "Display 1".to_string(),
            kind: "screen".to_string(),
        })
    }
}

fn video_caps_available() -> VideoCapabilities {
    VideoCapabilities {
        available: true,
        source_picker: None,
        max_duration_ms: 120_000,
        max_width: 1920,
        max_height: 1080,
        max_fps: 30,
        max_bytes: 500 * 1024 * 1024,
    }
}

struct FakeVideoBackend {
    started: AtomicBool,
    finished: AtomicBool,
    stopped: AtomicBool,
    cancelled: AtomicBool,
    fail_stop: AtomicBool,
    fail_cancel: AtomicBool,
    return_invalid: bool,
}

impl FakeVideoBackend {
    fn new() -> Self {
        Self {
            started: AtomicBool::new(false),
            finished: AtomicBool::new(false),
            stopped: AtomicBool::new(false),
            cancelled: AtomicBool::new(false),
            fail_stop: AtomicBool::new(false),
            fail_cancel: AtomicBool::new(false),
            return_invalid: false,
        }
    }

    fn invalid() -> Self {
        Self {
            return_invalid: true,
            ..Self::new()
        }
    }
}

impl VideoBackend for FakeVideoBackend {
    fn backend_name(&self) -> &str {
        "fake-video"
    }

    fn capabilities(&self) -> VideoCapabilities {
        video_caps_available()
    }

    fn start(&self, _request: &VideoStartRequest) -> CaptureResult<()> {
        self.started.store(true, Ordering::SeqCst);
        self.finished.store(false, Ordering::SeqCst);
        Ok(())
    }

    fn finished(&self) -> bool {
        self.finished.load(Ordering::SeqCst)
    }

    fn stop(&self) -> CaptureResult<CapturedVideo> {
        if self.fail_stop.swap(false, Ordering::SeqCst) {
            return Err(CaptureCommandError::new("backend_busy", "Stop failed."));
        }
        self.stopped.store(true, Ordering::SeqCst);
        Ok(CapturedVideo {
            mime: if self.return_invalid {
                "video/mp4".to_string()
            } else {
                "video/webm".to_string()
            },
            bytes: if self.return_invalid {
                b"not-video".to_vec()
            } else {
                tiny_webm()
            },
            width: 1280,
            height: 720,
            duration_ms: 1000,
            fps: 30.0,
            frame_count: Some(30),
        })
    }

    fn cancel(&self) -> CaptureResult<()> {
        if self.fail_cancel.swap(false, Ordering::SeqCst) {
            return Err(CaptureCommandError::new("backend_busy", "Cancel failed."));
        }
        self.cancelled.store(true, Ordering::SeqCst);
        Ok(())
    }
}

struct FakeHotkeyRegistrar {
    during_register: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    threads: Mutex<Vec<std::thread::ThreadId>>,
    registrations: Mutex<Vec<String>>,
    unregistrations: Mutex<Vec<String>>,
    conflict: Mutex<Option<String>>,
}

impl FakeHotkeyRegistrar {
    fn new() -> Self {
        Self {
            during_register: Mutex::default(),
            threads: Mutex::default(),
            registrations: Mutex::new(Vec::new()),
            unregistrations: Mutex::new(Vec::new()),
            conflict: Mutex::new(None),
        }
    }
}

impl HotkeyRegistrar for FakeHotkeyRegistrar {
    fn backend_name(&self) -> &str {
        "fake"
    }

    fn register(&self, accelerator: &str) -> CaptureResult<()> {
        if let Some(callback) = self.during_register.lock().unwrap().take() {
            callback();
        }
        self.threads
            .lock()
            .unwrap()
            .push(std::thread::current().id());
        if self.conflict.lock().unwrap().as_deref() == Some(accelerator) {
            return Err(CaptureCommandError::new(
                "hotkey_conflict",
                "Hotkey is already registered.",
            ));
        }
        self.registrations
            .lock()
            .unwrap()
            .push(accelerator.to_string());
        Ok(())
    }

    fn unregister(&self, accelerator: &str) -> CaptureResult<()> {
        self.threads
            .lock()
            .unwrap()
            .push(std::thread::current().id());
        self.unregistrations
            .lock()
            .unwrap()
            .push(accelerator.to_string());
        Ok(())
    }
}

fn state_with_fakes(
    dir: PathBuf,
    now: Arc<AtomicU64>,
    video: Arc<FakeVideoBackend>,
) -> CaptureState {
    let clock: Arc<dyn Fn() -> u64 + Send + Sync> = Arc::new(move || now.load(Ordering::SeqCst));
    CaptureState::with_parts(
        Arc::new(FakeCaptureBackend::ok()),
        video,
        Arc::new(FakeHotkeyRegistrar::new()),
        DraftStore::new(dir),
        clock,
    )
}

#[test]
fn geometry_maps_multi_monitor_dpi_and_regions() {
    assert_eq!(format_unix_ms_rfc3339(0), "1970-01-01T00:00:00.000Z");
    assert!(format_unix_ms_rfc3339(unix_ms_now()).ends_with('Z'));

    let physical = logical_to_physical_rect(RectF::new(-1920.0, 0.0, 800.0, 600.0), 1.25).unwrap();
    assert_eq!(physical, RectF::new(-2400.0, 0.0, 1000.0, 750.0));
    let logical = physical_to_logical_rect(physical, 1.25).unwrap();
    assert!((logical.x + 1920.0).abs() < 1e-9);
    assert!((logical.width - 800.0).abs() < 1e-9);

    let bounds = RectF::new(-1920.0, 0.0, 1920.0, 1080.0);
    let region = RectF::new(0.5, 0.5, 0.5, 0.5);
    let mapped = normalized_region_to_logical(bounds, region).unwrap();
    assert_eq!(mapped, RectF::new(-960.0, 540.0, 960.0, 540.0));
    let physical_region = normalized_region_to_physical(bounds, region, 1.5).unwrap();
    assert_eq!(physical_region, RectF::new(-1440.0, 810.0, 1440.0, 810.0));

    let monitors = vec![
        MonitorInfo {
            id: "left".to_string(),
            bounds,
            scale_factor: 1.5,
            primary: false,
        },
        MonitorInfo {
            id: "primary".to_string(),
            bounds: RectF::new(0.0, 0.0, 2560.0, 1440.0),
            scale_factor: 1.0,
            primary: true,
        },
    ];
    assert_eq!(monitor_at_point(&monitors, -100.0, 100.0), Some(0));
    assert_eq!(monitor_at_point(&monitors, 100.0, 100.0), Some(1));
    assert_eq!(monitor_at_point(&monitors, 9000.0, 9000.0), None);
    assert_eq!(primary_monitor_index(&monitors), Some(1));
    assert!(rect_contains(
        bounds,
        RectF::new(-1900.0, 10.0, 100.0, 100.0)
    ));
    assert_eq!(
        clamp_rect_to_bounds(bounds, RectF::new(-2000.0, 0.0, 200.0, 100.0)),
        Some(RectF::new(-1920.0, 0.0, 120.0, 100.0))
    );
    assert_eq!(
        clamp_rect_to_bounds(bounds, RectF::new(100.0, 0.0, 200.0, 100.0)),
        None
    );

    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY, 9.0] {
        assert_eq!(
            validate_scale_factor(bad).unwrap_err().code,
            "invalid_scale_factor"
        );
    }
    for bad in [
        RectF::new(-0.1, 0.0, 0.5, 0.5),
        RectF::new(0.8, 0.0, 0.5, 0.5),
        RectF::new(0.0, 0.0, 0.0, 0.5),
        RectF::new(0.0, 0.0, f64::NAN, 0.5),
    ] {
        assert_eq!(
            validate_normalized_region(bad).unwrap_err().code,
            "invalid_region"
        );
    }
}

#[test]
fn hotkeys_validate_and_handle_conflicts_idempotently() {
    assert_eq!(
        validate_hotkey(" ctrl + shift + 4 ").unwrap(),
        "Ctrl+Shift+4"
    );
    assert_eq!(validate_hotkey("PrintScreen").unwrap(), "PrintScreen");
    assert_eq!(validate_hotkey("alt+f12").unwrap(), "Alt+F12");
    for bad in [
        "",
        "A",
        "Ctrl+Shift+",
        "Ctrl+Ctrl+A",
        "Ctrl+Shift+../x",
        "Ctrl+Shift+4\n",
        &"Ctrl+".repeat(20),
    ] {
        assert!(
            validate_hotkey(bad).is_err(),
            "expected {bad:?} to be rejected"
        );
    }

    let unavailable = HotkeyManager::new(Arc::new(UnavailableHotkeyRegistrar));
    let status = unavailable.status();
    assert!(!status.supported);
    assert_eq!(status.backend, "unavailable");
    let error = unavailable.register("Ctrl+Shift+4").unwrap_err();
    assert_eq!(error.code, "hotkey_unavailable");
    assert_eq!(
        unavailable.status().error.as_deref(),
        Some("hotkey_unavailable")
    );
    assert!(unavailable.unregister().unwrap().accelerator.is_none());

    let registrar = Arc::new(FakeHotkeyRegistrar::new());
    *registrar.conflict.lock().unwrap() = Some("Ctrl+Shift+C".to_string());
    let manager = HotkeyManager::new(registrar.clone());
    let first = manager.register("Ctrl+Shift+4").unwrap();
    assert_eq!(first.accelerator.as_deref(), Some("Ctrl+Shift+4"));
    // Same registration is idempotent.
    assert_eq!(
        manager
            .register("ctrl+shift+4")
            .unwrap()
            .accelerator
            .as_deref(),
        Some("Ctrl+Shift+4")
    );
    assert_eq!(registrar.registrations.lock().unwrap().len(), 1);
    // Switching unregisters the previous accelerator first.
    let second = manager.register("Alt+F10").unwrap();
    assert_eq!(second.accelerator.as_deref(), Some("Alt+F10"));
    assert_eq!(
        registrar.unregistrations.lock().unwrap().as_slice(),
        ["Ctrl+Shift+4"]
    );
    // Conflict fails closed and clears active state.
    let conflict = manager.register("Ctrl+Shift+C").unwrap_err();
    assert_eq!(conflict.code, "hotkey_conflict");
    assert!(manager.status().accelerator.is_none());
    assert_eq!(manager.status().error.as_deref(), Some("hotkey_conflict"));
    assert!(manager.unregister().unwrap().accelerator.is_none());
}

#[test]
fn system_backend_reports_platform_capabilities_and_validates_inputs() {
    let state = CaptureState::new(temp_dir("system"));
    let caps = state.capabilities();
    #[cfg(not(any(target_os = "linux", all(windows, feature = "windows-recording"))))]
    assert!(!caps.video.available);
    #[cfg(not(all(windows, feature = "windows-recording")))]
    assert_eq!(caps.video.source_picker, None);
    #[cfg(all(windows, feature = "windows-recording"))]
    {
        use atrium_desktop_lib::capture::media::VideoSourcePicker;
        assert_eq!(
            caps.video.source_picker,
            caps.video.available.then_some(VideoSourcePicker::Windows)
        );
        assert_eq!(caps.video.max_bytes, 64 * 1024 * 1024);
        assert_eq!(caps.video.max_duration_ms, 120_000);
    }
    assert_eq!(caps.platform, std::env::consts::OS);
    #[cfg(windows)]
    {
        assert!(caps.screenshots);
        assert!(caps.regions);
        assert!(caps.windows);
        assert_eq!(caps.backend, "windows-gdi");
        assert_eq!(caps.unavailable_reason, None);
        assert_eq!(state.hotkey_status().backend, "windows");
        assert!(state.hotkey_status().supported);
        // Invalid inputs are rejected by the manager before touching the OS registrar.
        assert_eq!(
            state.hotkey_register("Ctrl+Shift+../x").unwrap_err().code,
            "invalid_hotkey"
        );
    }
    #[cfg(target_os = "linux")]
    {
        assert_eq!(caps.backend, "xdg-desktop-portal");
        assert!(!caps.video.available || caps.screenshots);
        assert_eq!(caps.screenshots, caps.unavailable_reason.is_none());
        assert_eq!(state.hotkey_status().backend, "unavailable");
        assert!(!state.hotkey_status().supported);
        if caps.screenshots {
            let sources = state.list_sources().unwrap();
            assert!(!sources.is_empty());
            for source in sources {
                assert_eq!(source.id, format!("portal:{}", source.kind));
                assert!(source.preview_data_url.is_none());
            }
        } else {
            assert!(!caps.windows && !caps.regions);
            assert_eq!(
                state.list_sources().unwrap_err().code,
                "capture_backend_unavailable"
            );
        }
        // A forged ID must fail before asking the desktop for access, even
        // on a headless test runner. Thumbnails can never start a portal.
        for (mode, id) in [
            ("screen", "screen-1"),
            ("window", "portal:screen"),
            ("screen", "portal:window"),
            ("screen", "portal:99"),
        ] {
            let invalid = state
                .capture_snapshot(&SnapshotRequest {
                    mode: mode.into(),
                    source_id: Some(id.into()),
                    region: None,
                })
                .unwrap_err();
            assert_eq!(invalid.code, "invalid_source");
        }
        assert_eq!(
            state
                .capture_thumbnail(&ThumbnailRequest {
                    source_id: "portal:screen".into(),
                })
                .unwrap_err()
                .code,
            "capture_consent_required"
        );
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        assert!(!caps.screenshots);
        assert!(!caps.regions);
        assert!(!caps.windows);
        assert_eq!(caps.backend, "unavailable");
        assert_eq!(
            caps.unavailable_reason.as_deref(),
            Some("capture_backend_unavailable")
        );
        assert_eq!(
            state.list_sources().unwrap_err().code,
            "capture_backend_unavailable"
        );
        let snapshot = state
            .capture_snapshot(&SnapshotRequest {
                mode: "screen".to_string(),
                source_id: Some("screen-1".to_string()),
                region: None,
            })
            .unwrap_err();
        assert_eq!(snapshot.code, "capture_backend_unavailable");
        assert_eq!(state.hotkey_status().backend, "unavailable");
        assert!(!state.hotkey_status().supported);
    }

    // Invalid inputs are rejected before reaching the backend on every platform.
    for request in [
        SnapshotRequest {
            mode: "evil".to_string(),
            source_id: None,
            region: None,
        },
        SnapshotRequest {
            mode: "screen".to_string(),
            source_id: Some("../../etc".to_string()),
            region: None,
        },
        SnapshotRequest {
            mode: "region".to_string(),
            source_id: Some("screen-1".to_string()),
            region: None,
        },
        SnapshotRequest {
            mode: "region".to_string(),
            source_id: Some("screen-1".to_string()),
            region: Some(RectF::new(0.9, 0.0, 0.2, 0.2)),
        },
    ] {
        assert_eq!(
            validate_snapshot_request(&request).unwrap_err().code,
            "invalid_request"
        );
        assert_eq!(
            state.capture_snapshot(&request).unwrap_err().code,
            "invalid_request"
        );
    }
    assert!(validate_source_id("screen:1-A.b_c").is_ok());
    assert!(validate_source_id("../../x").is_err());
    assert!(validate_source_id("").is_err());
    assert!(validate_source_id(&"a".repeat(65)).is_err());

    // SystemCaptureBackend capability shape mirrors the state default.
    let backend = SystemCaptureBackend;
    assert_eq!(backend.platform(), std::env::consts::OS);
    #[cfg(windows)]
    {
        assert_eq!(backend.backend_name(), "windows-gdi");
        assert!(backend.capabilities().screenshots);
        assert!(backend.capabilities().regions);
        assert!(backend.capabilities().windows);
    }
    #[cfg(target_os = "linux")]
    assert_eq!(backend.backend_name(), "xdg-desktop-portal");
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        assert_eq!(backend.backend_name(), "unavailable");
        assert!(!backend.capabilities().screenshots);
    }
    assert!(!UnavailableVideoBackend.capabilities().available);
    assert_eq!(
        UnavailableVideoBackend
            .start(&VideoStartRequest {
                source_id: "screen-1".to_string(),
                consent: true,
                max_duration_ms: None,
                width: None,
                height: None,
                fps: None,
            })
            .unwrap_err()
            .code,
        "video_capture_unavailable"
    );
}

#[test]
fn fake_backend_captures_validated_snapshot_and_rejects_bad_backend_output() {
    let now = Arc::new(AtomicU64::new(1_700_000_000_000));
    let video = Arc::new(FakeVideoBackend::new());
    let state = state_with_fakes(temp_dir("fake"), now, video);
    let caps = state.capabilities();
    assert!(caps.screenshots && caps.regions && caps.windows);
    assert_eq!(caps.backend, "fake");
    assert_eq!(caps.platform, "test");
    let sources = state.list_sources().unwrap();
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].id, "screen-1");
    assert_eq!(sources[0].bounds.x, -1920.0);
    assert_eq!(sources[0].scale_factor, 1.5);

    let view = state
        .capture_snapshot(&SnapshotRequest {
            mode: "region".to_string(),
            source_id: Some("screen-1".to_string()),
            region: Some(RectF::new(0.25, 0.25, 0.5, 0.5)),
        })
        .unwrap();
    assert_eq!(view.mode, "region");
    assert_eq!(view.width, 1280);
    assert_eq!(view.logical_width, 800);
    assert_eq!(view.scale_factor, 1.25);
    assert_eq!(view.size_bytes, tiny_png().len() as u64);
    assert!(view.image_data_url.starts_with("data:image/png;base64,"));
    assert!(view.captured_at.ends_with('Z'));
    assert!(Uuid::parse_str(&view.id).is_ok());

    // Backend returning traversal ids or non-PNG bytes is rejected.
    let bad_source_clock: Arc<dyn Fn() -> u64 + Send + Sync> = Arc::new(|| 0);
    let bad_state = CaptureState::with_parts(
        Arc::new(FakeCaptureBackend {
            invalid_source: true,
            ..FakeCaptureBackend::ok()
        }),
        Arc::new(UnavailableVideoBackend),
        Arc::new(UnavailableHotkeyRegistrar),
        DraftStore::new(temp_dir("badsrc")),
        bad_source_clock,
    );
    assert_eq!(
        bad_state.list_sources().unwrap_err().code,
        "invalid_request"
    );

    let bad_image_state = CaptureState::with_parts(
        Arc::new(FakeCaptureBackend {
            bad_image: true,
            ..FakeCaptureBackend::ok()
        }),
        Arc::new(UnavailableVideoBackend),
        Arc::new(UnavailableHotkeyRegistrar),
        DraftStore::new(temp_dir("badimg")),
        Arc::new(|| 0),
    );
    assert_eq!(
        bad_image_state
            .capture_snapshot(&SnapshotRequest {
                mode: "screen".to_string(),
                source_id: Some("screen-1".to_string()),
                region: None,
            })
            .unwrap_err()
            .code,
        "invalid_capture"
    );
}

#[test]
fn snapshot_requires_the_chosen_capture_mode_and_source() {
    for wrong_source in [true, false] {
        let state = CaptureState::with_parts(
            Arc::new(FakeCaptureBackend {
                wrong_source,
                wrong_mode: !wrong_source,
                ..FakeCaptureBackend::ok()
            }),
            Arc::new(UnavailableVideoBackend),
            Arc::new(UnavailableHotkeyRegistrar),
            DraftStore::new(temp_dir("mismatch")),
            Arc::new(|| 0),
        );
        let result = state.capture_snapshot(&SnapshotRequest {
            mode: "region".to_owned(),
            source_id: Some("screen-1".to_owned()),
            region: Some(RectF::new(0.1, 0.1, 0.25, 0.25)),
        });
        assert_eq!(result.unwrap_err().code, "invalid_source");
    }
}

#[test]
fn capture_thumbnail_validates_source_id_output_bounds_and_errors() {
    let now = Arc::new(AtomicU64::new(1_700_000_000_000));
    let video = Arc::new(FakeVideoBackend::new());
    let state = state_with_fakes(temp_dir("thumbnail"), now, video);

    let request = ThumbnailRequest {
        source_id: "screen-1".to_string(),
    };
    assert!(validate_thumbnail_request(&request).is_ok());
    let view = state.capture_thumbnail(&request).unwrap();
    assert_eq!(view.source_id, "screen-1");
    assert_eq!(view.source_name, "Display 1");
    assert_eq!(view.kind, "screen");
    assert_eq!(view.mime, "image/png");
    assert!(view.width > 0 && view.width <= MAX_THUMBNAIL_WIDTH);
    assert!(view.height > 0 && view.height <= MAX_THUMBNAIL_HEIGHT);
    assert_eq!(view.size_bytes, tiny_png().len() as u64);
    assert!(view.image_data_url.starts_with("data:image/png;base64,"));
    assert!(view.captured_at.ends_with('Z'));

    // Invalid source ids are rejected before reaching any backend.
    for bad in ["", "../escape", "screen-1/../x", &"a".repeat(65)] {
        let bad_request = ThumbnailRequest {
            source_id: bad.to_string(),
        };
        assert_eq!(
            validate_thumbnail_request(&bad_request).unwrap_err().code,
            "invalid_request"
        );
        assert_eq!(
            state.capture_thumbnail(&bad_request).unwrap_err().code,
            "invalid_request"
        );
    }

    let make_state = |backend: FakeCaptureBackend| {
        CaptureState::with_parts(
            Arc::new(backend),
            Arc::new(UnavailableVideoBackend),
            Arc::new(UnavailableHotkeyRegistrar),
            DraftStore::new(temp_dir("thumbnail-bad")),
            Arc::new(|| 0),
        )
    };

    let bad_bytes = make_state(FakeCaptureBackend {
        bad_thumbnail: true,
        ..FakeCaptureBackend::ok()
    });
    assert_eq!(
        bad_bytes.capture_thumbnail(&request).unwrap_err().code,
        "invalid_capture"
    );

    let oversized = make_state(FakeCaptureBackend {
        oversized_thumbnail: true,
        ..FakeCaptureBackend::ok()
    });
    assert_eq!(
        oversized.capture_thumbnail(&request).unwrap_err().code,
        "capture_too_large"
    );

    let mismatched = make_state(FakeCaptureBackend {
        mismatched_thumbnail: true,
        ..FakeCaptureBackend::ok()
    });
    assert_eq!(
        mismatched.capture_thumbnail(&request).unwrap_err().code,
        "invalid_capture"
    );

    // The Linux portal never grants a passive thumbnail.
    let unavailable = CaptureState::new(temp_dir("thumbnail-unavailable"));
    let error = unavailable.capture_thumbnail(&request).unwrap_err();
    #[cfg(target_os = "linux")]
    assert_eq!(error.code, "capture_consent_required");
    #[cfg(not(any(windows, target_os = "linux")))]
    assert_eq!(error.code, "capture_backend_unavailable");
    #[cfg(windows)]
    assert!(error.code == "invalid_source" || error.code == "capture_failed");
    assert_eq!(
        unavailable
            .capture_thumbnail(&ThumbnailRequest {
                source_id: "../escape".to_string(),
            })
            .unwrap_err()
            .code,
        "invalid_request"
    );
}

fn invoke(window: &WebviewWindow<MockRuntime>, command: &str, body: Value) -> Result<Value, Value> {
    get_ipc_response(
        window,
        InvokeRequest {
            cmd: command.to_owned(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: window.url().expect("local capture window URL"),
            body: tauri::ipc::InvokeBody::Json(body),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_owned(),
        },
    )
    .map(|body| body.deserialize().unwrap())
}

#[test]
fn capture_ipc_runs_native_work_off_the_dispatch_thread_and_respects_exit() {
    use atrium_desktop_lib::capture::commands;
    let dir = temp_dir("capture-dispatch");
    let backend = Arc::new(FakeCaptureBackend::ok());
    let keys = Arc::new(FakeHotkeyRegistrar::new());
    let app = mock_builder()
        .manage(BackendState::new(
            dir.clone(),
            Arc::new(MemoryCredentialBackend::new()),
        ))
        .manage(CaptureState::with_parts(
            backend.clone(),
            Arc::new(UnavailableVideoBackend),
            keys.clone(),
            DraftStore::new(dir),
            Arc::new(|| 1000),
        ))
        .invoke_handler(tauri::generate_handler![
            commands::capture_thumbnail,
            commands::capture_snapshot,
            commands::capture_hotkey_register,
            commands::capture_hotkey_unregister,
            commands::capture_hotkey_status,
        ])
        .build(mock_context(noop_assets()))
        .unwrap();
    let window = WebviewWindowBuilder::new(&app, "capture", Default::default())
        .build()
        .unwrap();
    let call = |cmd, args| invoke(&window, cmd, args);
    let preview = json!({"request":{"source_id":"screen-1"}});
    let opt_in = json!({"accelerator":"Ctrl+Shift+4"});
    call("capture_thumbnail", preview.clone()).unwrap();
    call("capture_hotkey_register", opt_in.clone()).unwrap();
    call("capture_hotkey_unregister", json!({})).unwrap();
    assert!(call("capture_hotkey_status", json!({})).unwrap()["accelerator"].is_null());
    let ui = std::thread::current().id();
    assert_ne!(backend.preview_thread.lock().unwrap().unwrap(), ui);
    assert_eq!(keys.threads.lock().unwrap().len(), 2);
    assert!(!keys.threads.lock().unwrap().contains(&ui));

    let handle = app.handle().clone();
    *keys.during_register.lock().unwrap() = Some(Box::new(move || {
        use tauri::Emitter;
        handle
            .emit("atrium://auth-changed", json!({"status":"signed_out"}))
            .unwrap();
    }));
    assert_eq!(
        call("capture_hotkey_register", opt_in.clone()).unwrap_err()["code"],
        "capture_cancelled"
    );
    assert!(app
        .state::<CaptureState>()
        .hotkey_status()
        .accelerator
        .is_none());
    assert_eq!(keys.unregistrations.lock().unwrap().len(), 2);

    let handle = app.handle().clone();
    *keys.during_register.lock().unwrap() = Some(Box::new(move || {
        handle
            .state::<CaptureState>()
            .video_owner_destroyed("capture");
    }));
    assert_eq!(
        call("capture_hotkey_register", opt_in.clone()).unwrap_err()["code"],
        "capture_cancelled"
    );
    assert!(app
        .state::<CaptureState>()
        .hotkey_status()
        .accelerator
        .is_none());
    assert_eq!(keys.unregistrations.lock().unwrap().len(), 3);

    app.state::<BackendState>().request_exit();
    assert!(call("capture_thumbnail", preview).is_err());
    assert!(call("capture_hotkey_register", opt_in).is_err());
    assert!(call("capture_snapshot", json!({"request":{"mode":"screen"}})).is_err());
    assert_eq!(keys.threads.lock().unwrap().len(), 6);
}

#[test]
fn video_ipc_requires_the_initiating_window_and_current_recording() {
    use atrium_desktop_lib::capture::commands;

    let dir = temp_dir("video-ipc");
    let now = Arc::new(AtomicU64::new(1_000));
    let video = Arc::new(FakeVideoBackend::new());
    let app = mock_builder()
        .manage(BackendState::new(
            dir.clone(),
            Arc::new(MemoryCredentialBackend::new()),
        ))
        .manage(state_with_fakes(dir, now, video.clone()))
        .invoke_handler(tauri::generate_handler![
            commands::capture_capabilities,
            commands::capture_snapshot,
            commands::capture_video_start,
            commands::capture_video_finished,
            commands::capture_video_stop,
            commands::capture_video_cancel,
        ])
        .build(mock_context(noop_assets()))
        .unwrap();
    let hub = WebviewWindowBuilder::new(&app, "hub", Default::default())
        .build()
        .unwrap();
    let other = WebviewWindowBuilder::new(&app, "capture", Default::default())
        .build()
        .unwrap();
    let state = app.state::<CaptureState>();
    let page = |window: &WebviewWindow<MockRuntime>| {
        invoke(window, "capture_capabilities", json!({})).unwrap()["capture_page_id"].clone()
    };
    let previous = page(&hub);
    let other_page = page(&other);
    // A reload between the IPC invoke and the blocking thread taking the
    // reservation leaves the native window visible with its original label.
    assert!(state.video_owner_destroyed("hub").is_none());
    let current = page(&hub);
    for stale in [&previous, &other_page, &Value::Null] {
        let response = invoke(
            &hub,
            "capture_video_start",
            json!({"capturePageId":stale,"request":{"source_id":"screen-1","consent":true}}),
        );
        assert_eq!(response.unwrap_err()["code"], "video_not_recording");
        assert!(!state.recording());
    }
    assert!(current.is_string());
    assert_ne!(current, previous);
    assert_ne!(current, other_page);
    assert_eq!(page(&other), other_page);
    assert_eq!(page(&hub), current);
    let start = || {
        invoke(
            &hub,
            "capture_video_start",
            json!({
                "capturePageId": current,
                "request": {"source_id":"screen-1","consent":true}
            }),
        )
        .unwrap()
    };
    let first = start();
    #[cfg(any(target_os = "linux", windows))]
    {
        let response = invoke(
            &hub,
            "capture_snapshot",
            json!({"request": {"mode": "screen", "source_id": "screen-1"}}),
        );
        assert_eq!(
            response.unwrap_err()["code"],
            "video_already_recording",
            "snapshot must never hide the window that owns Stop and Cancel"
        );
        assert!(state.keep_visible("hub"));
        assert!(state.recording());
    }
    let args = json!({"recordingId":first["recording_id"],"window":"hub"});
    assert_eq!(
        invoke(&hub, "capture_video_finished", args.clone()).unwrap(),
        false
    );
    for command in [
        "capture_video_stop",
        "capture_video_cancel",
        "capture_video_finished",
    ] {
        assert!(invoke(&other, command, args.clone()).is_err());
        assert!(invoke(&hub, command, json!({})).is_err());
        assert!(state.recording());
    }
    assert!(!video.stopped.load(Ordering::SeqCst));
    assert!(!video.cancelled.load(Ordering::SeqCst));
    assert!(
        invoke(&hub, "capture_video_stop", args.clone()).unwrap()["media_data_url"]
            .as_str()
            .unwrap()
            .starts_with("data:video/webm;")
    );
    let next = start();
    assert_ne!(first["recording_id"], next["recording_id"]);
    for command in [
        "capture_video_stop",
        "capture_video_cancel",
        "capture_video_finished",
    ] {
        assert!(invoke(&hub, command, args.clone()).is_err());
        assert!(state.recording());
    }
    assert!(!video.cancelled.load(Ordering::SeqCst));
    let cancel = json!({"recordingId":next["recording_id"]});
    assert_eq!(
        invoke(&hub, "capture_video_cancel", cancel).unwrap()["recording"],
        false
    );
    assert!(!state.recording());
    assert!(video.cancelled.load(Ordering::SeqCst));
}

#[test]
fn throttled_window_can_collect_a_natively_finished_clip_once_within_its_original_limits() {
    let now = Arc::new(AtomicU64::new(1_000));
    let video = Arc::new(FakeVideoBackend::new());
    let state = state_with_fakes(temp_dir("video-late"), now.clone(), video.clone());
    for limit in [1_000, 500] {
        let id = state
            .video_start(
                "capture",
                &VideoStartRequest {
                    source_id: "screen-1".into(),
                    consent: true,
                    max_duration_ms: Some(limit),
                    width: None,
                    height: None,
                    fps: None,
                },
            )
            .unwrap()
            .recording_id
            .unwrap();
        assert!(!state.video_finished("capture", &id).unwrap());
        video.finished.store(true, Ordering::SeqCst);
        now.fetch_add(60_000, Ordering::SeqCst);
        assert!(state.video_finished("capture", &id).unwrap());
        assert!(state.recording());
        let result = state.video_stop("capture", &id);
        if limit == 1_000 {
            assert_eq!(result.unwrap().duration_ms, limit);
        } else {
            let err = result.unwrap_err();
            assert_eq!(err.code, "video_duration_exceeded");
            assert!(err.recording_ended);
        }
        assert!(!state.recording());
        assert!(!video.cancelled.load(Ordering::SeqCst));
        assert!(state.video_finished("capture", &id).is_err());
        assert!(state.video_stop("capture", &id).is_err());
    }
}

#[test]
fn video_keeps_ownership_and_blocks_restart_until_the_backend_confirms_shutdown() {
    let now = Arc::new(AtomicU64::new(1_000));
    let video = Arc::new(FakeVideoBackend::new());
    let state = state_with_fakes(temp_dir("video-retry"), now.clone(), video.clone());
    let request = VideoStartRequest {
        source_id: "screen-1".to_string(),
        consent: true,
        max_duration_ms: Some(5_000),
        width: None,
        height: None,
        fps: None,
    };
    let id = state
        .video_start("hub", &request)
        .unwrap()
        .recording_id
        .unwrap();
    video.fail_stop.store(true, Ordering::SeqCst);
    assert_eq!(
        state.video_stop("hub", &id).unwrap_err().code,
        "backend_busy"
    );
    assert!(state.recording());
    assert_eq!(
        state.video_start("brief", &request).unwrap_err().code,
        "video_already_recording"
    );
    video.fail_cancel.store(true, Ordering::SeqCst);
    assert_eq!(
        state.video_cancel("hub", &id).unwrap_err().code,
        "backend_busy"
    );
    assert!(state.recording());
    now.store(7_000, Ordering::SeqCst);
    video.fail_cancel.store(true, Ordering::SeqCst);
    assert_eq!(
        state.video_stop("hub", &id).unwrap_err().code,
        "backend_busy"
    );
    assert!(state.recording());
    assert_eq!(
        state.video_stop("hub", &id).unwrap_err().code,
        "video_duration_exceeded"
    );
    assert!(!state.recording());
    assert!(video.cancelled.load(Ordering::SeqCst));
}

#[test]
fn video_checks_the_actual_result_against_the_consented_limits() {
    let state = state_with_fakes(
        temp_dir("video-limits"),
        Arc::new(AtomicU64::new(1_000)),
        Arc::new(FakeVideoBackend::new()),
    );
    for (duration, width, height, fps, error) in [
        (500, 1280, 720, 30, "video_duration_exceeded"),
        (1000, 800, 720, 30, "video_limit_exceeded"),
        (1000, 1280, 360, 30, "video_limit_exceeded"),
        (1000, 1280, 720, 15, "video_limit_exceeded"),
    ] {
        let id = state
            .video_start(
                "hub",
                &VideoStartRequest {
                    source_id: "screen-1".to_string(),
                    consent: true,
                    max_duration_ms: Some(duration),
                    width: Some(width),
                    height: Some(height),
                    fps: Some(fps),
                },
            )
            .unwrap()
            .recording_id
            .unwrap();
        let rejection = state.video_stop("hub", &id).unwrap_err();
        assert_eq!(rejection.code, error);
        assert_eq!(json!(rejection)["recording_ended"], true);
        assert!(!state.recording());
    }
}

#[test]
fn video_session_requires_consent_caps_and_cleans_up() {
    let now = Arc::new(AtomicU64::new(1_000));
    let video = Arc::new(FakeVideoBackend::new());
    let state = state_with_fakes(temp_dir("video"), now.clone(), video.clone());
    let start = |consent: bool, width: Option<u32>, fps: Option<u32>| VideoStartRequest {
        source_id: "screen-1".to_string(),
        consent,
        max_duration_ms: None,
        width,
        height: None,
        fps,
    };
    assert_eq!(
        state
            .video_start("hub", &start(false, None, None))
            .unwrap_err()
            .code,
        "consent_required"
    );
    assert!(!video.started.load(Ordering::SeqCst));
    assert_eq!(
        state
            .video_start("hub", &start(true, Some(4000), None))
            .unwrap_err()
            .code,
        "video_limit_exceeded"
    );
    assert_eq!(
        state
            .video_start("hub", &start(true, None, Some(60)))
            .unwrap_err()
            .code,
        "video_limit_exceeded"
    );
    assert_eq!(
        state
            .video_start("hub", &start(true, Some(0), None))
            .unwrap_err()
            .code,
        "video_limit_exceeded"
    );

    let status = state
        .video_start("hub", &start(true, Some(1280), Some(30)))
        .unwrap();
    let id = status.recording_id.unwrap();
    assert!(status.recording);
    assert!(
        state.recording(),
        "restart must be blocked during recording"
    );
    assert_eq!(status.started_at_ms, Some(1_000));
    assert_eq!(status.max_duration_ms, 120_000);
    assert!(video.started.load(Ordering::SeqCst));
    assert_eq!(
        state
            .video_start("hub", &start(true, None, None))
            .unwrap_err()
            .code,
        "video_already_recording"
    );

    now.store(2_000, Ordering::SeqCst);
    let result = state.video_stop("hub", &id).unwrap();
    assert!(!state.recording());
    assert_eq!(result.mime, "video/webm");
    assert_eq!(result.duration_ms, 1_000);
    assert_eq!(result.width, 1280);
    assert!(result.media_data_url.starts_with("data:video/webm;base64,"));
    assert!(video.stopped.load(Ordering::SeqCst));
    assert_eq!(
        state.video_stop("hub", &id).unwrap_err().code,
        "video_not_recording"
    );

    // Duration cap is checked against the injected clock and cancels the backend.
    let id = state
        .video_start("hub", &start(true, None, None))
        .unwrap()
        .recording_id
        .unwrap();
    now.store(2_000 + 120_001, Ordering::SeqCst);
    assert_eq!(
        state.video_stop("hub", &id).unwrap_err().code,
        "video_duration_exceeded"
    );
    assert!(video.cancelled.load(Ordering::SeqCst));

    // Explicit cancel returns to idle idempotently.
    let id = state
        .video_start("hub", &start(true, None, None))
        .unwrap()
        .recording_id
        .unwrap();
    let cancelled = state.video_cancel("hub", &id).unwrap();
    assert!(!state.recording());
    assert!(!cancelled.recording);
    assert!(state
        .video_cancel("hub", &id)
        .unwrap()
        .started_at_ms
        .is_none());

    // Invalid backend output is rejected.
    let bad_video = Arc::new(FakeVideoBackend::invalid());
    let bad_state = state_with_fakes(temp_dir("badvideo"), Arc::new(AtomicU64::new(0)), bad_video);
    let id = bad_state
        .video_start("hub", &start(true, None, None))
        .unwrap()
        .recording_id
        .unwrap();
    assert_eq!(
        bad_state.video_stop("hub", &id).unwrap_err().code,
        "invalid_capture"
    );

    // Unavailable backend fails closed even with consent.
    let unavailable = CaptureState::with_parts(
        Arc::new(FakeCaptureBackend::ok()),
        Arc::new(UnavailableVideoBackend),
        Arc::new(FakeHotkeyRegistrar::new()),
        DraftStore::new(temp_dir("video-unavailable")),
        Arc::new(|| 0),
    );
    assert!(!unavailable.capabilities().video.available);
    assert_eq!(
        unavailable
            .video_start("hub", &start(true, None, None))
            .unwrap_err()
            .code,
        "video_capture_unavailable"
    );
    assert!(unavailable.capabilities().video.max_duration_ms > 0);
}

#[test]
fn draft_ipc_isolates_accounts_profiles_and_origins_and_leaves_unowned_files_intact() {
    use atrium_desktop_lib::capture::commands;
    use atrium_desktop_lib::commands::compute_auth_status;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let dir = temp_dir("account-drafts");
    let legacy = DraftStore::new(dir.clone());
    let legacy_id = new_draft_id();
    legacy
        .save_draft(draft_value(&legacy_id, &tiny_png()))
        .unwrap();
    let legacy_before = legacy.load_draft(&legacy_id).unwrap().unwrap();
    let credentials = Arc::new(MemoryCredentialBackend::new());
    let app = mock_builder()
        .manage(BackendState::new(dir.clone(), credentials.clone()))
        .manage(CaptureState::new(dir.clone()))
        .invoke_handler(tauri::generate_handler![
            commands::capture_draft_save,
            commands::capture_draft_load,
            commands::capture_draft_list,
            commands::capture_draft_delete,
        ])
        .build(mock_context(noop_assets()))
        .unwrap();
    let window = WebviewWindowBuilder::new(&app, "capture", Default::default())
        .build()
        .unwrap();
    let state = app.state::<BackendState>();
    let a = TcpListener::bind("127.0.0.1:0").unwrap();
    let b = TcpListener::bind("127.0.0.1:0").unwrap();
    let authenticate = |listener: &TcpListener, profile_id: &str, account_id: &str| {
        let url = format!("http://{}", listener.local_addr().unwrap());
        let profile = Profile::with_id(Some(profile_id), "Test profile", &url).unwrap();
        state
            .update_settings(|settings| {
                settings.upsert_profile(profile.clone())?;
                settings.active_profile_id = Some(profile.id.clone());
                Ok(())
            })
            .unwrap();
        credentials
            .set(
                &profile.id,
                &StoredCredential::Pat {
                    token: format!("atr_pat_TEST_{}", Uuid::new_v4().simple()),
                },
            )
            .unwrap();
        let body = json!({
            "account": {"id": account_id, "status": "active"},
            "principal": {"kind":"pat", "account_id":account_id},
        })
        .to_string();
        let server = listener.try_clone().unwrap();
        let response = std::thread::spawn(move || {
            let (mut socket, _) = server.accept().unwrap();
            let mut request = [0; 4096];
            let n = socket.read(&mut request).unwrap();
            assert!(request[..n].starts_with(b"GET /api/v1/auth/me "));
            write!(socket, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        });
        let status = tauri::async_runtime::block_on(compute_auth_status(None, &state, &profile));
        response.join().unwrap();
        assert_eq!(status.status, "authenticated");
        json!({"profileId": profile_id, "serverUrl": url, "accountId": account_id})
    };
    let first = new_draft_id();
    let other = new_draft_id();
    let owner = authenticate(&a, "one", &first);
    let list = |scope: &Value| invoke(&window, "capture_draft_list", json!({"owner":scope}));
    assert_eq!(
        list(&owner).unwrap(),
        json!([]),
        "a new account must not inherit legacy drafts"
    );
    assert!(invoke(&window, "capture_draft_list", json!({})).is_err());
    let id = new_draft_id();
    let mut draft = draft_value(&id, &tiny_png());
    draft["summary"] = json!("Account-specific queued image");
    let save = |scope: &Value, value: &Value| {
        invoke(
            &window,
            "capture_draft_save",
            json!({"owner":scope,"draft":value}),
        )
    };
    let load = |scope: &Value| {
        invoke(
            &window,
            "capture_draft_load",
            json!({"owner":scope, "draftId":id}),
        )
    };
    let delete = |scope: &Value, revision: &Value| {
        invoke(
            &window,
            "capture_draft_delete",
            json!({"owner":scope, "draftId":id, "expectedRevision":revision}),
        )
    };
    let original = save(&owner, &draft).unwrap();
    assert_eq!(list(&owner).unwrap()[0]["upload_state"], "queued");
    assert_eq!(load(&owner).unwrap()["draft"]["summary"], draft["summary"]);
    assert!(invoke(
        &window,
        "capture_draft_load",
        json!({"owner":owner, "draftId":legacy_id})
    )
    .unwrap()
    .is_null());
    for (server, profile, account) in [
        (&a, "one", &other),
        (&a, "two", &first),
        (&b, "one", &first),
    ] {
        let next = authenticate(server, profile, account);
        assert_eq!(list(&next).unwrap(), json!([]));
        assert!(load(&next).unwrap().is_null());
        for result in [
            list(&owner),
            load(&owner),
            save(&owner, &draft),
            delete(&owner, &original["revision"]),
        ] {
            assert_eq!(result.unwrap_err()["code"], "account_changed");
        }
        let mut own_copy = draft.clone();
        own_copy["summary"] = json!("Independent copy");
        let saved = save(&next, &own_copy).unwrap();
        assert_eq!(load(&next).unwrap()["draft"]["summary"], "Independent copy");
        delete(&next, &saved["revision"]).unwrap();
        assert!(load(&next).unwrap().is_null());
    }
    let returned = authenticate(&a, "one", &first);
    assert_eq!(
        load(&returned).unwrap()["draft"]["summary"],
        draft["summary"]
    );
    credentials
        .set(
            "one",
            &StoredCredential::Pat {
                token: format!("atr_pat_TEST_{}", Uuid::new_v4().simple()),
            },
        )
        .unwrap();
    assert_eq!(list(&owner).unwrap_err()["code"], "account_changed");
    credentials.delete("one").unwrap();
    assert!(load(&owner).is_err());
    assert!(delete(&owner, &original["revision"]).is_err());
    assert_eq!(
        legacy.load_draft(&legacy_id).unwrap().unwrap(),
        legacy_before
    );
    assert_eq!(legacy.list_drafts().unwrap().len(), 1);
}

#[test]
fn a_reopened_store_recovers_an_interrupted_upload_but_a_clone_cannot_reclaim_it() {
    let root = temp_dir("draft-interrupted");
    let store = DraftStore::new(root.clone());
    let id = new_draft_id();
    let mut draft = draft_value(&id, &tiny_png());
    let queued = store.save_draft(draft.clone()).unwrap();
    draft["upload_state"] = json!("uploading");
    let upload = store
        .save_revision("capture", draft, Some(&queued.revision))
        .unwrap();
    assert!(
        store
            .clone()
            .load_revision(&id)
            .unwrap()
            .unwrap()
            .upload_active
    );
    drop(store);
    let reopened = DraftStore::new(root);
    let saved = reopened.load_revision(&id).unwrap().unwrap();
    assert!(!saved.upload_active);
    assert_eq!(saved.revision, upload.revision);
    assert_eq!(
        saved.draft["idempotency_key"],
        format!("desktop-capture:{id}")
    );
    let mut draft = saved.draft;
    draft["upload_state"] = json!("queued");
    let recovered = reopened
        .save_revision("hub", draft, Some(&saved.revision))
        .unwrap();
    assert_eq!(recovered.upload_state, "queued");
    assert_eq!(
        reopened.load_draft(&id).unwrap().unwrap()["idempotency_key"],
        format!("desktop-capture:{id}")
    );
}

#[cfg(windows)]
#[test]
fn a_sharing_violation_during_replace_retains_the_original_json_and_immutable_media() {
    use std::os::windows::fs::OpenOptionsExt;
    let store = DraftStore::new(temp_dir("draft-sharing"));
    let id = new_draft_id();
    let mut draft = draft_value(&id, &tiny_png());
    let saved = store.save_draft(draft.clone()).unwrap();
    let dir = store.root().join(&id);
    let bytes = std::fs::read(dir.join("draft.json")).unwrap();
    let hold = |name| {
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(dir.join(name))
            .unwrap()
    };
    let metadata = hold("draft.json");
    draft["summary"] = json!("Revised note");
    draft.as_object_mut().unwrap().remove("media_data_url");
    assert_eq!(
        store
            .save_revision("hub", draft.clone(), Some(&saved.revision))
            .unwrap_err()
            .code,
        "draft_store_failed"
    );
    assert_eq!(std::fs::read(dir.join("draft.json")).unwrap(), bytes);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
    drop(metadata);
    let _media = hold("media.bin");
    store
        .save_revision("hub", draft, Some(&saved.revision))
        .unwrap();
    let stored = store.load_draft(&id).unwrap().unwrap();
    assert_eq!(stored["summary"], "Revised note");
    assert_eq!(stored["media_data_url"], png_data_url(&tiny_png()));
}

#[test]
fn reserving_a_queued_upload_preserves_the_saved_intent_and_excludes_recovery_copies() {
    let store = DraftStore::new(temp_dir("draft-intent"));
    let id = new_draft_id();
    let draft = draft_value(&id, &tiny_png());
    let saved = store.save_draft(draft.clone()).unwrap();
    for (field, value) in [
        ("project_id", json!(new_draft_id())),
        ("summary", json!("Changed after consent")),
        (
            "idempotency_key",
            json!(format!("desktop-capture:{}", new_draft_id())),
        ),
        ("trace_json", Value::Null),
    ] {
        let mut next = draft.clone();
        next["upload_state"] = json!("uploading");
        next[field] = value;
        assert_eq!(
            store
                .save_revision("capture", next, Some(&saved.revision))
                .unwrap_err()
                .code,
            "draft_changed"
        );
    }
    let mut recovery = draft_value(&new_draft_id(), &tiny_png());
    recovery["idempotency_key"] = json!("capture-recovery:v1:local:project");
    assert_eq!(
        store.save_draft(recovery.clone()).unwrap_err().code,
        "invalid_draft"
    );
    recovery["upload_state"] = json!("local");
    let copy = store.save_draft(recovery.clone()).unwrap();
    recovery["upload_state"] = json!("queued");
    recovery["idempotency_key"] = json!(format!("desktop-capture:{}", new_draft_id()));
    assert!(store
        .save_revision("capture", recovery, Some(&copy.revision))
        .is_err());
}

#[cfg(windows)]
#[test]
fn failed_removal_keeps_both_draft_files_for_the_next_open() {
    use std::os::windows::fs::OpenOptionsExt;
    for locked in ["draft.json", "media.bin"] {
        let store = DraftStore::new(temp_dir("draft-delete"));
        let id = new_draft_id();
        let saved = store.save_draft(draft_value(&id, &tiny_png())).unwrap();
        let before = store.load_draft(&id).unwrap().unwrap();
        let file = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(store.root().join(&id).join(locked))
            .unwrap();
        let delete = || store.delete_draft("capture", &id, Some(&saved.revision));
        assert_eq!(delete().unwrap_err().code, "draft_store_failed");
        drop(file);
        assert_eq!(store.load_draft(&id).unwrap().unwrap(), before);
        delete().unwrap();
        assert!(store.list_drafts().unwrap().is_empty());
        assert_eq!(std::fs::read_dir(store.root()).unwrap().count(), 0);
    }
}

#[test]
fn list_cleans_only_temporary_draft_files_owned_by_the_store_after_interruption() {
    let store = DraftStore::new(temp_dir("draft-cleanup"));
    let id = new_draft_id();
    let draft = draft_value(&id, &tiny_png());
    store.save_draft(draft).unwrap();
    let before = store.load_draft(&id).unwrap().unwrap();
    let temp_file = format!(".draft.json.{}.tmp", Uuid::new_v4());
    let live_dir = store.root().join(&id);
    private_write(&live_dir.join(&temp_file), b"interrupted update");
    let foreign = store.root().join(".creating-manual");
    private_directory(&foreign);
    private_write(&foreign.join("media.bin"), b"keep");
    let unrelated = store.root().join(format!(".deleting-{}", Uuid::new_v4()));
    private_directory(&unrelated);
    private_write(&unrelated.join("other.txt"), b"keep");
    private_write(&unrelated.join("media.bin"), b"keep too");
    for prefix in [".creating-", ".deleting-"] {
        let interrupted = store.root().join(format!("{prefix}{}", Uuid::new_v4()));
        private_directory(&interrupted);
        private_write(&interrupted.join(&temp_file), b"incomplete");
        private_write(&interrupted.join("media.bin"), &tiny_png());
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::PermissionsExt;
            // Even a recognized name is insufficient when the object is exposed.
            for path in [interrupted.clone(), interrupted.join("media.bin")] {
                let original = path.metadata().unwrap().permissions();
                let mut exposed = original.clone();
                exposed.set_mode(original.mode() | 0o040);
                std::fs::set_permissions(&path, exposed).unwrap();
                assert_eq!(store.list_drafts().unwrap().len(), 1);
                assert_eq!(
                    std::fs::read(interrupted.join(&temp_file)).unwrap(),
                    b"incomplete"
                );
                assert_eq!(
                    std::fs::read(interrupted.join("media.bin")).unwrap(),
                    tiny_png()
                );
                std::fs::set_permissions(path, original).unwrap();
            }
        }
        assert_eq!(store.list_drafts().unwrap().len(), 1);
        assert!(!interrupted.exists());
        assert_eq!(store.load_draft(&id).unwrap().unwrap(), before);
    }
    assert!(!live_dir.join(temp_file).exists());
    assert_eq!(std::fs::read(foreign.join("media.bin")).unwrap(), b"keep");
    assert_eq!(std::fs::read(unrelated.join("other.txt")).unwrap(), b"keep");
    assert_eq!(
        std::fs::read(unrelated.join("media.bin")).unwrap(),
        b"keep too"
    );
}

#[test]
fn delete_refuses_unknown_files_inside_a_draft_before_removing_either_part() {
    let store = DraftStore::new(temp_dir("draft-unknown-file"));
    let id = new_draft_id();
    let saved = store.save_draft(draft_value(&id, &tiny_png())).unwrap();
    let before = store.load_draft(&id).unwrap().unwrap();
    let keep = store.root().join(&id).join("other.txt");
    std::fs::write(&keep, b"keep").unwrap();
    assert!(store
        .delete_draft("capture", &id, Some(&saved.revision))
        .is_err());
    assert_eq!(store.load_draft(&id).unwrap().unwrap(), before);
    assert_eq!(std::fs::read(keep).unwrap(), b"keep");
}

#[cfg(windows)]
#[test]
fn readonly_media_is_not_partially_removed_or_left_behind() {
    let store = DraftStore::new(temp_dir("draft-readonly"));
    let id = new_draft_id();
    let saved = store.save_draft(draft_value(&id, &tiny_png())).unwrap();
    let before = store.load_draft(&id).unwrap().unwrap();
    let file = store.root().join(&id).join("media.bin");
    let original = std::fs::metadata(&file).unwrap().permissions();
    let mut readonly = original.clone();
    readonly.set_readonly(true);
    std::fs::set_permissions(&file, readonly).unwrap();
    let remove = || store.delete_draft("capture", &id, Some(&saved.revision));
    assert_eq!(remove().unwrap_err().code, "draft_store_failed");
    assert_eq!(store.load_draft(&id).unwrap().unwrap(), before);
    std::fs::set_permissions(&file, original).unwrap();
    remove().unwrap();
    assert_eq!(std::fs::read_dir(store.root()).unwrap().count(), 0);
}

#[test]
fn a_stored_draft_cannot_point_at_another_id_or_different_media() {
    for changed in ["directory", "truncated", "same_size"] {
        let store = DraftStore::new(temp_dir("draft-identity"));
        let id = new_draft_id();
        let other = new_draft_id();
        let png = tiny_png();
        store.save_draft(draft_value(&id, &png)).unwrap();
        let dir = store.root().join(&id);
        let media = dir.join("media.bin");
        let lookup = match changed {
            "directory" => {
                std::fs::rename(dir, store.root().join(&other)).unwrap();
                &other
            }
            "truncated" => {
                std::fs::write(media, &png[..8]).unwrap();
                &id
            }
            _ => {
                let mut bytes = png;
                bytes[10] ^= 1;
                std::fs::write(media, bytes).unwrap();
                &id
            }
        };
        assert!(store.load_draft(lookup).is_err(), "accepted {changed}");
        if changed != "same_size" {
            assert!(store.list_drafts().unwrap().is_empty(), "listed {changed}");
        }
    }
}

#[test]
fn a_rejected_resave_leaves_the_original_media_and_metadata_together() {
    let store = DraftStore::new(temp_dir("draft-unchanged"));
    let id = new_draft_id();
    let mut png = tiny_png();
    let saved = store.save_draft(draft_value(&id, &png)).unwrap();
    let original = store.load_draft(&id).unwrap().unwrap();
    let dir = store.root().join(&id);
    let metadata = std::fs::read(dir.join("draft.json")).unwrap();
    // The old two-step save would replace media.bin and then fail writing metadata.
    std::fs::create_dir(dir.join(".draft.json.tmp")).unwrap();
    png[10] ^= 1;
    assert_eq!(
        store
            .save_revision("capture", draft_value(&id, &png), Some(&saved.revision))
            .unwrap_err()
            .code,
        "draft_media_changed"
    );
    assert_eq!(std::fs::read(dir.join("draft.json")).unwrap(), metadata);
    assert_eq!(std::fs::read(dir.join("media.bin")).unwrap(), tiny_png());
    assert_eq!(store.load_draft(&id).unwrap().unwrap(), original);
}

#[test]
fn draft_store_redacts_bounds_and_contains_paths() {
    let dir = temp_dir("drafts");
    let store = DraftStore::new(dir.clone());
    let draft_id = new_draft_id();
    let png = tiny_png();
    let draft = draft_value(&draft_id, &png);
    let summary = store.save_draft(draft).unwrap();
    assert_eq!(summary.draft_id, draft_id);
    assert_eq!(summary.upload_state, "queued");
    assert!(!summary.title.contains("atr_pat_TEST_"));
    assert!(summary.title.contains(REDACTED));

    let draft_dir = store.root().join(&draft_id);
    let stored_json = std::fs::read_to_string(draft_dir.join("draft.json")).unwrap();
    assert!(stored_json.contains(REDACTED));
    for secret in [
        "atr_pat_TEST_",
        "hunter2",
        "supersecrettoken",
        "supersecret",
        "querysecret",
        "summarysecret",
        "tracesecret",
        "tracesecrettoken",
        "secret@example",
    ] {
        assert!(
            !stored_json.contains(secret),
            "stored draft must not contain {secret}"
        );
    }
    assert!(draft_dir.join("media.bin").metadata().unwrap().len() > 0);
    assert_eq!(std::fs::read(draft_dir.join("media.bin")).unwrap(), png);

    let loaded = store.load_draft(&draft_id).unwrap().unwrap();
    assert_eq!(
        loaded.get("media_data_url").and_then(Value::as_str),
        Some(png_data_url(&png).as_str())
    );
    let trace_text = loaded.get("trace_json").and_then(Value::as_str).unwrap();
    let trace: Value = serde_json::from_str(trace_text).unwrap();
    assert!(!trace_text.contains("tracesecret"));
    assert!(trace.is_object());
    let loaded_text = serde_json::to_string(&loaded).unwrap();
    assert!(!loaded_text.contains("hunter2"));
    assert!(loaded_text.contains(REDACTED));

    let listed = store.list_drafts().unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].draft_id, draft_id);

    // Traversal/invalid ids never touch the filesystem.
    for bad_id in [
        "../evil",
        "..\\evil",
        "C:\\temp\\evil",
        "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e3",
        "0193b7A2-5C1E-7F30-9A44-2B8F1C6D9E30",
        "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e3/",
        "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e3\u{0}",
    ] {
        assert!(
            validate_draft_id(bad_id).is_err(),
            "expected {bad_id:?} rejected"
        );
        assert!(store.load_draft(bad_id).is_err());
    }
    assert!(store.load_draft(&new_draft_id()).unwrap().is_none());
    store
        .delete_draft("capture", &draft_id, Some(&summary.revision))
        .unwrap();
    assert!(store.load_draft(&draft_id).unwrap().is_none());
    store
        .delete_draft("capture", &draft_id, Some(&summary.revision))
        .unwrap();
    assert!(store.list_drafts().unwrap().is_empty());

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(store.root())
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o700);
        // Re-save to inspect file permissions.
        let id2 = new_draft_id();
        store.save_draft(draft_value(&id2, &png)).unwrap();
        let dir_mode = std::fs::metadata(store.root().join(&id2))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(dir_mode, 0o700);
        let file_mode = std::fs::metadata(store.root().join(&id2).join("draft.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(file_mode, 0o600);
    }
}

#[test]
fn draft_store_rejects_oversize_bad_media_unknown_fields_and_quota() {
    let dir = temp_dir("draft-limits");
    let store = DraftStore::new(dir.clone());
    let png = tiny_png();
    let id1 = new_draft_id();

    let mut unknown = draft_value(&id1, &png);
    unknown
        .as_object_mut()
        .unwrap()
        .insert("token".to_string(), json!("atr_pat_TEST_secret"));
    assert_eq!(store.save_draft(unknown).unwrap_err().code, "invalid_draft");

    let mut bad_magic = draft_value(&id1, &png);
    bad_magic["media_data_url"] = json!(format!(
        "data:image/png;base64,{}",
        base64::encode(b"jpegbytes")
    ));
    bad_magic["media"]["size_bytes"] = json!(9);
    assert_eq!(
        store.save_draft(bad_magic).unwrap_err().code,
        "invalid_media"
    );

    let mut size_mismatch = draft_value(&id1, &png);
    size_mismatch["media"]["size_bytes"] = json!(png.len() + 1);
    assert_eq!(
        store.save_draft(size_mismatch).unwrap_err().code,
        "invalid_draft"
    );

    let mut bad_source = draft_value(&id1, &png);
    bad_source["source"] = json!("extension");
    assert_eq!(
        store.save_draft(bad_source).unwrap_err().code,
        "invalid_draft"
    );

    let mut bad_state = draft_value(&id1, &png);
    bad_state["upload_state"] = json!("uploaded");
    assert_eq!(
        store.save_draft(bad_state).unwrap_err().code,
        "invalid_draft"
    );
    let mut stale_receipt = draft_value(&id1, &png);
    stale_receipt["receipt"] = json!({"capture_id":new_draft_id(), "round_id":new_draft_id()});
    assert_eq!(
        store.save_draft(stale_receipt).unwrap_err().code,
        "invalid_draft"
    );

    let small_metadata = DraftStore::with_limits(
        dir.join("small-meta"),
        DraftLimits {
            max_metadata_bytes: 128,
            max_image_bytes: 64,
            max_video_bytes: 64,
            max_trace_bytes: 64,
            max_annotations: 1,
            max_drafts: 1,
        },
    );
    let id2 = new_draft_id();
    let mut small_draft = draft_value(&id2, &png);
    small_draft["trace_json"] = Value::Null;
    assert_eq!(
        small_metadata.save_draft(small_draft).unwrap_err().code,
        "draft_too_large"
    );

    let small_image = DraftStore::with_limits(
        dir.join("small-media"),
        DraftLimits {
            max_image_bytes: 4,
            ..DraftLimits::default()
        },
    );
    let id3 = new_draft_id();
    let mut big_media = draft_value(&id3, &png);
    big_media["media"]["size_bytes"] = json!(png.len() + 100);
    assert_eq!(
        small_image.save_draft(big_media).unwrap_err().code,
        "payload_too_large"
    );

    let quota = DraftStore::with_limits(
        dir.join("quota"),
        DraftLimits {
            max_drafts: 1,
            ..DraftLimits::default()
        },
    );
    let id4 = new_draft_id();
    let saved = quota.save_draft(draft_value(&id4, &png)).unwrap();
    let id5 = new_draft_id();
    assert_eq!(
        quota.save_draft(draft_value(&id5, &png)).unwrap_err().code,
        "draft_quota_exceeded"
    );
    // Updating the existing draft is allowed at quota.
    quota
        .save_revision("capture", draft_value(&id4, &png), Some(&saved.revision))
        .unwrap();
    assert_eq!(quota.list_drafts().unwrap().len(), 1);
}

#[test]
fn redaction_handles_czech_utf8_text_without_panicking() {
    for text in [
        "Budeš řešit Design/Capture/Brief",
        "Bahožel, tohle je český text",
        "Příliš žluťoučký kůň úpěl ďábelské ódy",
        "Během úprav se nic nerozbije",
        "Obnovit všechny změny a pokračovat",
    ] {
        assert_eq!(redact_text(text), text);
        let once = redact_text(text);
        assert_eq!(redact_text(&once), once);
    }

    let mixed = "Budeš řešit Bearer topsecretvalue a Basic dXNlcjpwYXNz";
    let redacted = redact_text(mixed);
    assert!(!redacted.contains("topsecretvalue"));
    assert!(!redacted.contains("dXNlcjpwYXNz"));
    assert!(redacted.contains("Budeš"));
    assert!(redacted.contains(REDACTED));
}

#[test]
fn draft_store_saves_czech_text_without_panicking() {
    let dir = temp_dir("drafts-czech");
    let store = DraftStore::new(dir);
    let draft_id = new_draft_id();
    let png = tiny_png();
    let mut draft = draft_value(&draft_id, &png);
    draft["page_title"] = json!("Budeš měnit nastavení");
    draft["summary"] = json!("Budeš řešit Design/Capture/Brief. Příliš žluťoučký kůň.");
    draft["annotations"][0]["note"] = json!("Bahožel, tohle je česká poznámka.");

    let summary = store.save_draft(draft).unwrap();
    assert_eq!(summary.title, "Budeš měnit nastavení");

    let loaded = store.load_draft(&draft_id).unwrap().unwrap();
    assert_eq!(loaded["page_title"], json!("Budeš měnit nastavení"));
    assert_eq!(
        loaded["summary"],
        json!("Budeš řešit Design/Capture/Brief. Příliš žluťoučký kůň.")
    );
    assert_eq!(
        loaded["annotations"][0]["note"],
        json!("Bahožel, tohle je česká poznámka.")
    );
}

#[test]
fn redaction_scrubs_tokens_headers_urls_and_json() {
    let text = "Authorization: Bearer abcdef123456\nCookie: atrium_session=supersecret\n\
        token=querysecret password=hunter2 atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz \
        https://user:pass@example.test/path?access_token=urlsecret&ok=1 \
        eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.signaturevalue";
    let redacted = redact_text(text);
    for secret in [
        "abcdef123456",
        "supersecret",
        "querysecret",
        "hunter2",
        "atr_pat_TEST_",
        "user:pass",
        "urlsecret",
        "signaturevalue",
    ] {
        assert!(!redacted.contains(secret), "leaked {secret} in {redacted}");
    }
    assert!(redacted.contains(REDACTED));
    assert!(redacted.contains("ok=1"));
    let once = redact_text(text);
    assert_eq!(redact_text(&once), once);

    let json_value = json!({
        "note": "Bearer topsecretvalue",
        "token": "plain-token-value",
        "nested": [{ "password": "nested-secret" }, "https://u:p@host.test/?sig=abc"],
        "nullable_secret": null,
        "safe": "Display 1"
    });
    let redacted_json = redact_json_value(&json_value);
    let encoded = serde_json::to_string(&redacted_json).unwrap();
    for secret in [
        "topsecretvalue",
        "plain-token-value",
        "nested-secret",
        "u:p",
        "sig=abc",
    ] {
        assert!(!encoded.contains(secret));
    }
    assert!(encoded.contains("Display 1"));
    assert!(redacted_json["nullable_secret"].is_null());
}

#[test]
fn multipart_upload_envelope_redacts_and_orders_parts() {
    let pure_parts = build_multipart(
        "test-boundary",
        &[
            MultipartPart {
                name: "metadata",
                filename: None,
                content_type: "application/json",
                bytes: b"{}",
            },
            MultipartPart {
                name: "media",
                filename: Some("capture.png"),
                content_type: "image/png",
                bytes: b"PNG",
            },
        ],
    );
    let text = String::from_utf8(pure_parts).unwrap();
    assert!(text.starts_with("--test-boundary\r\nContent-Disposition: form-data; name=\"metadata\"\r\nContent-Type: application/json\r\n\r\n{}\r\n"));
    assert!(text.contains("name=\"media\"; filename=\"capture.png\""));
    assert!(text.ends_with("--test-boundary--\r\n"));

    let mut request = valid_upload_request();
    request.task_id = Some(TASK_ID.to_string());
    request.metadata["task_id"] = json!(TASK_ID);
    request.metadata["summary"] = json!("Note token=metadatasecret password=hunter2");
    let envelope = build_upload_envelope(&request).unwrap();
    assert_eq!(
        envelope.path,
        format!("/api/v1/projects/{PROJECT_ID}/captures")
    );
    assert_eq!(envelope.idempotency_key, request.idempotency_key);
    assert!(envelope
        .content_type
        .starts_with("multipart/form-data; boundary=atrium-"));
    let body_text = String::from_utf8_lossy(&envelope.body);
    let metadata_pos = body_text.find("name=\"metadata\"").unwrap();
    let media_pos = body_text.find("name=\"media\"").unwrap();
    let trace_pos = body_text.find("name=\"trace\"").unwrap();
    assert!(metadata_pos < media_pos && media_pos < trace_pos);
    assert!(body_text.contains("filename=\"capture.png\""));
    assert!(body_text.contains("Content-Type: image/png"));
    assert!(body_text.contains("filename=\"trace.json\""));
    assert!(body_text.contains("Content-Type: application/json"));
    let metadata: Value = serde_json::from_str(&envelope.metadata_json).unwrap();
    assert_eq!(metadata["task_id"], TASK_ID);
    assert!(!envelope.metadata_json.contains("metadatasecret"));
    assert!(!envelope.metadata_json.contains("hunter2"));
    assert!(envelope.metadata_json.contains(REDACTED));
    assert!(!body_text.contains("tracesecret"));
    assert!(!body_text.contains("supersecret"));
    assert!(body_text.contains(REDACTED));
    assert_eq!(envelope.media_size, tiny_png().len());
    assert!(envelope.trace_size.is_some());

    // Validation failures are typed and happen before network access.
    type UploadMutation = Box<dyn Fn(&mut UploadRequest)>;
    let invalid_cases: Vec<UploadMutation> = vec![
        Box::new(|r| r.project_id = "../escape".to_string()),
        Box::new(|r| r.project_id = PROJECT_ID.to_uppercase()),
        Box::new(|r| r.idempotency_key = "  ".to_string()),
        Box::new(|r| r.idempotency_key = "x".repeat(201)),
        Box::new(|r| r.media_base64 = "not base64!".to_string()),
        Box::new(|r| r.media_base64 = base64::encode(b"not-a-png")),
        Box::new(|r| r.media_mime = "image/gif".to_string()),
        Box::new(|r| r.media_mime = "video/webm".to_string()),
        Box::new(|r| r.metadata["source"] = json!("extension")),
        Box::new(|r| r.metadata["unknown"] = json!(true)),
        Box::new(|r| r.metadata["summary"] = json!("x".repeat(4001))),
        Box::new(|r| r.metadata["kind"] = json!("video")),
        Box::new(|r| r.metadata["task_id"] = json!(TASK_ID)),
        Box::new(|r| r.media_filename = Some("../evil.png".to_string())),
        Box::new(|r| r.trace_mime = Some("text/plain".to_string())),
        Box::new(|r| r.trace_base64 = Some(base64::encode(b"[]"))),
        Box::new(|r| {
            r.trace_base64 = None;
            r.trace_mime = None;
            r.metadata["kind"] = json!("trace");
        }),
    ];
    for (index, mutate) in invalid_cases.iter().enumerate() {
        let mut candidate = valid_upload_request();
        mutate(&mut candidate);
        let error = build_upload_envelope(&candidate)
            .expect_err(&format!("case {index} should be rejected"));
        assert!(
            matches!(
                error.code.as_str(),
                "invalid_request"
                    | "invalid_base64"
                    | "unsupported_media_type"
                    | "invalid_media"
                    | "invalid_trace"
            ),
            "unexpected error code {} for case {index}",
            error.code
        );
    }
    assert_eq!(
        validate_idempotency_key(" ke\ny").unwrap_err().code,
        "invalid_request"
    );
    assert_eq!(validate_idempotency_key(" ok-123 ").unwrap(), "ok-123");
    assert_eq!(
        base64::decode(&base64::encode(b"atrium")).unwrap(),
        b"atrium"
    );
    assert_eq!(base64::decode("abc").unwrap_err().code, "invalid_base64");
    assert_eq!(base64::decode("ab=c").unwrap_err().code, "invalid_base64");
}

#[tokio::test]
async fn delayed_auth_rejection_cannot_sign_out_the_new_account() {
    use atrium_desktop_lib::commands::compute_auth_status;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", server.local_addr().unwrap());
    let profile = Profile::with_id(Some("local"), "Local", &url).unwrap();
    let credentials = Arc::new(MemoryCredentialBackend::new());
    let state = BackendState::new(temp_dir("auth-switch"), credentials.clone());
    state
        .update_settings(|settings| {
            settings.upsert_profile(profile.clone())?;
            settings.active_profile_id = Some(profile.id.clone());
            Ok(())
        })
        .unwrap();
    let replacement = StoredCredential::Pat {
        token: format!("atr_pat_TEST_{}", Uuid::new_v4().simple()),
    };
    credentials
        .set(
            "local",
            &StoredCredential::Pat {
                token: format!("atr_pat_TEST_{}", Uuid::new_v4().simple()),
            },
        )
        .unwrap();
    let keys = credentials.clone();
    let next = replacement.clone();
    let response = std::thread::spawn(move || {
        let (mut socket, _) = server.accept().unwrap();
        let mut request = [0; 4096];
        let n = socket.read(&mut request).unwrap();
        assert!(request[..n].starts_with(b"GET /api/v1/auth/me "));
        keys.set("local", &next).unwrap();
        write!(
            socket,
            "HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
    });
    let result = compute_auth_status(None, &state, &profile).await;
    response.join().unwrap();
    assert_ne!(result.status, "authenticated");
    assert_eq!(result.error.unwrap().code, "account_changed");
    assert_eq!(credentials.get("local").unwrap(), Some(replacement));
}

#[tokio::test]
async fn authenticated_transport_fails_closed_without_credentials_or_valid_ids() {
    use atrium_desktop_lib::identity::AccountScope;
    let config_dir = temp_dir("backend-config");
    let credentials = Arc::new(MemoryCredentialBackend::new());
    let state = BackendState::new(config_dir, credentials.clone());
    let profile = Profile::with_id(Some("local"), "Local", "http://127.0.0.1:9").unwrap();
    let owner = AccountScope {
        profile_id: profile.id.clone(),
        server_url: profile.server_url.clone(),
        account_id: new_draft_id(),
    };
    state
        .update_settings(|settings| {
            settings.upsert_profile(profile.clone())?;
            settings.active_profile_id = Some(profile.id.clone());
            Ok(())
        })
        .unwrap();

    let request = valid_upload_request();
    let error = atrium_desktop_lib::capture::upload::perform_upload(None, &state, &owner, request)
        .await
        .unwrap_err();
    assert_eq!(error.code, "auth_required");
    assert_eq!(error.status, Some(401));
    assert!(!error.retryable);

    credentials
        .set(
            &profile.id,
            &StoredCredential::Pat {
                token: "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz".to_string(),
            },
        )
        .unwrap();
    // A keyring entry alone does not prove which account owns a queued draft.
    let unverified = atrium_desktop_lib::capture::upload::perform_upload(
        None,
        &state,
        &owner,
        valid_upload_request(),
    )
    .await
    .unwrap_err();
    assert_eq!(unverified.code, "account_changed");
    // With a credential present, invalid request payloads still fail before network.
    let mut bad_request = valid_upload_request();
    bad_request.project_id = "not-a-uuid".to_string();
    let error =
        atrium_desktop_lib::capture::upload::perform_upload(None, &state, &owner, bad_request)
            .await
            .unwrap_err();
    assert_eq!(error.code, "invalid_request");

    let create_error = atrium_desktop_lib::capture::upload::perform_create_task(
        None,
        &state,
        &owner,
        "../bad",
        "key-1",
        &json!({ "title": "Fix overlap", "kind": "visual_task" }),
    )
    .await
    .unwrap_err();
    assert_eq!(create_error.code, "invalid_request");

    let bad_queue = atrium_desktop_lib::capture::upload::perform_create_task(
        None,
        &state,
        &owner,
        CAPTURE_ID,
        "key-queue",
        &json!({ "title": "Fix overlap", "queue": "yes" }),
    )
    .await
    .unwrap_err();
    assert_eq!(bad_queue.code, "invalid_request");

    let attach_error = atrium_desktop_lib::capture::upload::perform_attach_capture(
        None,
        &state,
        &owner,
        CAPTURE_ID,
        "key-2",
        &json!({ "task_id": "bad" }),
    )
    .await
    .unwrap_err();
    assert_eq!(attach_error.code, "invalid_request");

    let missing_cred_state = BackendState::new(
        temp_dir("backend-config-2"),
        Arc::new(MemoryCredentialBackend::new()),
    );
    let profile2 = Profile::with_id(Some("other"), "Other", "http://127.0.0.1:9").unwrap();
    missing_cred_state
        .update_settings(|settings| {
            settings.upsert_profile(profile2.clone())?;
            settings.active_profile_id = Some(profile2.id.clone());
            Ok(())
        })
        .unwrap();
    let intake = atrium_desktop_lib::capture::upload::perform_create_task(
        None,
        &missing_cred_state,
        &AccountScope {
            profile_id: profile2.id,
            ..owner
        },
        CAPTURE_ID,
        "key-3",
        &json!({
            "title": "Fix overlap",
            "kind": "implementation",
            "role_key": "orchestrator",
            "queue": true
        }),
    )
    .await
    .unwrap_err();
    assert_eq!(intake.code, "auth_required");
    assert_eq!(intake.status, Some(401));
}
