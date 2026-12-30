use super::*;
use crate::capture::{
    drafts::DraftStore,
    hotkey::UnavailableHotkeyRegistrar,
    media::{
        video_capabilities_unavailable, CapturedVideo, SystemCaptureBackend, VideoBackend,
        VideoCapabilities,
    },
};
use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc, Arc,
    },
    time::Duration,
};
use tauri::test::{mock_builder, mock_context, noop_assets, MockRuntime};

struct SlowShutdown {
    attempts: AtomicUsize,
    entered: mpsc::Sender<usize>,
}

impl VideoBackend for SlowShutdown {
    fn backend_name(&self) -> &str {
        "synthetic"
    }

    fn capabilities(&self) -> VideoCapabilities {
        VideoCapabilities {
            available: true,
            ..video_capabilities_unavailable()
        }
    }

    fn start(&self, _: &VideoStartRequest) -> CaptureResult<()> {
        Ok(())
    }

    fn stop(&self) -> CaptureResult<CapturedVideo> {
        panic!("discarded recordings must never be collected")
    }

    fn remaining(&self) -> Option<Duration> {
        Some(Duration::from_millis(650))
    }

    fn cancel(&self) -> CaptureResult<()> {
        let attempt = self.attempts.fetch_add(1, Ordering::SeqCst) + 1;
        self.entered.send(attempt).unwrap();
        if attempt <= 4 {
            Err(CaptureCommandError::new("capture_busy", "Closing.").with_retryable(true))
        } else {
            Ok(())
        }
    }
}

fn app() -> (
    tauri::App<MockRuntime>,
    Arc<SlowShutdown>,
    mpsc::Receiver<usize>,
) {
    let (entered, next) = mpsc::channel();
    let recorder = Arc::new(SlowShutdown {
        attempts: AtomicUsize::new(0),
        entered,
    });
    let app = mock_builder()
        .manage(CaptureState::with_parts(
            Arc::new(SystemCaptureBackend),
            recorder.clone(),
            Arc::new(UnavailableHotkeyRegistrar),
            DraftStore::new("unused".into()),
            Arc::new(|| 10_000),
        ))
        .build(mock_context(noop_assets()))
        .unwrap();
    (app, recorder, next)
}

fn request() -> VideoStartRequest {
    VideoStartRequest {
        source_id: "screen:0".into(),
        consent: true,
        width: None,
        height: None,
        fps: None,
        max_duration_ms: Some(1000),
    }
}

#[test]
fn start_reports_native_time_spent_waiting_for_the_first_frame() {
    let (app, recorder, _next) = app();
    recorder.attempts.store(4, Ordering::SeqCst);
    let state = app.state::<CaptureState>();
    let status = state.video_start("hub", &request()).unwrap();
    let payload = serde_json::to_value(&status).unwrap();
    assert_eq!(payload["max_duration_ms"], 1000);
    assert_eq!(payload["started_at_ms"], 9650);
    assert_eq!(payload["remaining_ms"], 650);
    let cancelled = state
        .video_cancel("hub", &status.recording_id.unwrap())
        .unwrap();
    assert!(serde_json::to_value(cancelled)
        .unwrap()
        .get("remaining_ms")
        .is_none());
}

#[test]
fn page_unload_must_match_the_active_window_and_id_before_cleanup() {
    let (app, recorder, next) = app();
    let state = app.state::<CaptureState>();
    let hub = tauri::WebviewWindowBuilder::new(&app, "hub", Default::default())
        .build()
        .unwrap();
    let other = tauri::WebviewWindowBuilder::new(&app, "capture", Default::default())
        .build()
        .unwrap();
    let ticket = state
        .video_start("hub", &request())
        .unwrap()
        .recording_id
        .unwrap();
    let abandon = |window, id| {
        tauri::async_runtime::block_on(capture_video_cancel(window, id, Some(true))).unwrap_err()
    };
    assert_eq!(abandon(other, ticket.clone()).code, "video_not_recording");
    assert_eq!(
        abandon(hub.clone(), "old".into()).code,
        "video_not_recording"
    );
    assert_eq!(recorder.attempts.load(Ordering::SeqCst), 0);
    assert!(state.pending_video_discard("hub").is_none());
    recorder.attempts.store(3, Ordering::SeqCst);
    assert_eq!(abandon(hub, ticket.clone()).code, "capture_busy");
    assert_eq!(next.recv_timeout(Duration::from_secs(3)).unwrap(), 4);
    assert_eq!(next.recv_timeout(Duration::from_secs(3)).unwrap(), 5);
    assert!(state.video_finished("hub", &ticket).is_err());
    assert!(!state.recording());
}

#[test]
fn owner_loss_collects_a_late_shutdown_after_the_fast_retries() {
    let (app, recorder, next) = app();
    let state = app.state::<CaptureState>();
    let request = request();
    let ticket = state
        .video_start("hub", &request)
        .unwrap()
        .recording_id
        .unwrap();
    owner_destroyed(app.handle(), "hub");
    assert!(!state.schedule_video_cleanup(&ticket));
    for attempt in 1..=4 {
        assert_eq!(
            next.recv_timeout(Duration::from_secs(5))
                .expect("lost cleanup worker"),
            attempt
        );
        assert!(state.recording());
        assert_eq!(
            state.video_start("hub", &request).unwrap_err().code,
            "video_already_recording"
        );
    }
    assert_eq!(next.recv_timeout(Duration::from_secs(5)).unwrap(), 5);
    // The control lock orders this read after the backend's final return.
    assert_eq!(
        state.video_finished("hub", &ticket).unwrap_err().code,
        "video_not_recording"
    );
    assert!(!state.recording());
    let replacement = state
        .video_start("hub", &request)
        .unwrap()
        .recording_id
        .unwrap();
    state.discard_abandoned_video(&ticket).unwrap();
    assert_eq!(recorder.attempts.load(Ordering::SeqCst), 5);
    assert!(state.recording());
    state.video_cancel("hub", &replacement).unwrap();
}
