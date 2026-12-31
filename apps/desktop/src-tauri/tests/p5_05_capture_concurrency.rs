//! No portal, display, hotkey registration or media IO.
use atrium_desktop_lib::capture::{
    drafts::DraftStore,
    hotkey::UnavailableHotkeyRegistrar,
    media::{
        video_capabilities_unavailable, CapturedVideo, SystemCaptureBackend, VideoBackend,
        VideoCapabilities, VideoOwner, VideoSourcePicker, VideoStartRequest,
    },
    CaptureCommandError, CaptureResult, CaptureState,
};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst},
        mpsc, Arc, Mutex,
    },
    thread,
    time::Duration,
};

#[derive(Default)]
struct Recorder {
    picker: Mutex<Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>>,
    closing: Mutex<Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>>,
    starts: AtomicUsize,
    live: AtomicBool,
    fail: AtomicBool,
    panic: AtomicBool,
    cancel_fails: AtomicBool,
    system_picker: AtomicBool,
    owner: Mutex<Option<VideoOwner>>,
    clock: AtomicU64,
}

impl VideoBackend for Recorder {
    fn backend_name(&self) -> &str {
        "synthetic"
    }
    fn capabilities(&self) -> VideoCapabilities {
        VideoCapabilities {
            available: true,
            source_picker: self
                .system_picker
                .load(SeqCst)
                .then_some(VideoSourcePicker::Windows),
            ..video_capabilities_unavailable()
        }
    }
    fn start_owned(&self, request: &VideoStartRequest, owner: VideoOwner) -> CaptureResult<()> {
        assert!(!owner.lost());
        *self.owner.lock().unwrap() = Some(owner);
        self.start(request)
    }
    fn start(&self, _: &VideoStartRequest) -> CaptureResult<()> {
        self.starts.fetch_add(1, SeqCst);
        let picker = self.picker.lock().unwrap().take();
        if let Some((entered, release)) = picker {
            entered.send(()).unwrap();
            release.recv_timeout(Duration::from_secs(10)).unwrap();
        }
        self.live.store(true, SeqCst);
        assert!(!self.panic.swap(false, SeqCst), "synthetic startup panic");
        if self.fail.swap(false, SeqCst) {
            return Err(CaptureCommandError::new("capture_failed", "Start failed."));
        }
        Ok(())
    }
    fn stop(&self) -> CaptureResult<CapturedVideo> {
        panic!("unexpected stop")
    }
    fn finished(&self) -> bool {
        panic!("unexpected poll")
    }
    fn cancel(&self) -> CaptureResult<()> {
        if let Some((entered, release)) = self.closing.lock().unwrap().take() {
            entered.send(()).unwrap();
            release.recv_timeout(Duration::from_secs(10)).unwrap();
        }
        if self.cancel_fails.swap(false, SeqCst) {
            return Err(CaptureCommandError::new("backend_busy", "Cancel failed."));
        }
        self.live.store(false, SeqCst);
        Ok(())
    }
}

#[test]
fn owner_destruction_cannot_block_the_window_thread_on_a_slow_cancel() {
    let (state, recorder) = fixture();
    let id = state
        .video_start("hub", &request())
        .unwrap()
        .recording_id
        .unwrap();
    let (entered, wait) = mpsc::channel();
    let (release, resume) = mpsc::channel();
    *recorder.closing.lock().unwrap() = Some((entered, resume));
    let owner = state.clone();
    let cancel = thread::spawn(move || owner.video_cancel("hub", &id));
    wait.recv_timeout(Duration::from_secs(3)).unwrap();
    let (done, ready) = mpsc::channel();
    let lifecycle = state.clone();
    let destroy = thread::spawn(move || {
        done.send(lifecycle.video_owner_destroyed("hub")).unwrap();
    });
    let before_release = ready.recv_timeout(Duration::from_secs(1));
    assert!(state.recording());
    release.send(()).unwrap();
    cancel.join().unwrap().unwrap();
    destroy.join().unwrap();
    assert!(before_release
        .expect("window thread waited for backend")
        .is_some());
    assert!(!state.recording());
    assert!(!recorder.live.load(SeqCst));
}

fn fixture() -> (Arc<CaptureState>, Arc<Recorder>) {
    let recorder = Arc::new(Recorder::default());
    let clock = recorder.clone();
    let state = CaptureState::with_parts(
        Arc::new(SystemCaptureBackend),
        recorder.clone(),
        Arc::new(UnavailableHotkeyRegistrar),
        DraftStore::new("unused".into()),
        Arc::new(move || clock.clock.load(SeqCst)),
    );
    (Arc::new(state), recorder)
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

fn pause_picker(recorder: &Recorder) -> (mpsc::Receiver<()>, mpsc::Sender<()>) {
    let (entered, wait) = mpsc::channel();
    let (release, resume) = mpsc::channel();
    *recorder.picker.lock().unwrap() = Some((entered, resume));
    (wait, release)
}

#[test]
fn picker_rejects_competing_start_and_stale_controls_before_selection() {
    let (state, recorder) = fixture();
    let old = state
        .video_start("hub", &request())
        .unwrap()
        .recording_id
        .unwrap();
    state.video_cancel("hub", &old).unwrap();
    let (entered, release) = pause_picker(&recorder);
    let owner = state.clone();
    let start = thread::spawn(move || owner.video_start("hub", &request()));
    entered.recv_timeout(Duration::from_secs(3)).unwrap();
    assert!(state.recording());
    assert!(state.keep_visible("hub"));
    assert!(!state.keep_visible("capture"));
    assert!(state.video_owner_destroyed("capture").is_none());
    let peer = state.clone();
    let (done, wait) = mpsc::channel();
    let controls = thread::spawn(move || {
        assert_eq!(
            peer.video_start("capture", &request()).unwrap_err().code,
            "video_already_recording"
        );
        for label in ["hub", "capture"] {
            assert_eq!(
                peer.video_finished(label, &old).unwrap_err().code,
                "video_not_recording"
            );
            assert_eq!(
                peer.video_stop(label, &old).unwrap_err().code,
                "video_not_recording"
            );
            assert_eq!(
                peer.video_cancel(label, &old).unwrap_err().code,
                "video_not_recording"
            );
        }
        done.send(()).unwrap();
    });
    let before_selection = wait.recv_timeout(Duration::from_secs(2));
    recorder.clock.store(5000, SeqCst);
    release.send(()).unwrap();
    controls.join().unwrap();
    let status = start.join().unwrap().unwrap();
    assert_eq!(status.started_at_ms, Some(5000));
    assert_eq!(recorder.starts.load(SeqCst), 2);
    assert!(recorder.live.load(SeqCst));
    assert!(state.keep_visible("hub"));
    assert!(!state.keep_visible("capture"));
    state
        .video_cancel("hub", &status.recording_id.unwrap())
        .unwrap();
    before_selection.expect("controls waited for the picker");
}

#[test]
fn failed_start_discards_partial_recording_before_retry() {
    let (state, recorder) = fixture();
    recorder.fail.store(true, SeqCst);
    assert_eq!(
        state.video_start("hub", &request()).unwrap_err().code,
        "capture_failed"
    );
    assert!(!recorder.live.load(SeqCst));
    assert!(!state.recording());
    let id = state
        .video_start("hub", &request())
        .unwrap()
        .recording_id
        .unwrap();
    state.video_cancel("hub", &id).unwrap();
}

#[test]
fn startup_panic_cannot_leave_live_media_or_poison_restart_veto() {
    let (state, recorder) = fixture();
    recorder.panic.store(true, SeqCst);
    assert!(state.video_start("hub", &request()).is_err());
    assert!(!recorder.live.load(SeqCst));
    assert!(!state.recording());
}

#[test]
fn owner_lost_during_picker_discards_late_success() {
    let (state, recorder) = fixture();
    let (entered, release) = pause_picker(&recorder);
    let owner = state.clone();
    let start = thread::spawn(move || owner.video_start("capture", &request()));
    entered.recv_timeout(Duration::from_secs(3)).unwrap();
    assert!(!recorder.owner.lock().unwrap().as_ref().unwrap().lost());
    assert!(state.video_owner_destroyed("capture").is_none());
    assert!(recorder.owner.lock().unwrap().as_ref().unwrap().lost());
    assert!(state.recording());
    assert_eq!(
        state.video_start("capture", &request()).unwrap_err().code,
        "video_already_recording"
    );
    release.send(()).unwrap();
    assert_eq!(
        start.join().unwrap().unwrap_err().code,
        "video_not_recording"
    );
    assert!(!recorder.live.load(SeqCst));
    assert!(!state.recording());
}

#[test]
fn owner_must_be_visible_before_and_after_selection() {
    let (state, recorder) = fixture();
    for visible_initially in [false, true] {
        let visible = AtomicBool::new(visible_initially);
        let error = state
            .video_start_checked("hub", &request(), || {
                assert!(state.keep_visible("hub"));
                assert!(!state.keep_visible("capture"));
                visible.swap(false, SeqCst)
            })
            .unwrap_err();
        assert_eq!(error.code, "video_not_recording");
        assert_eq!(recorder.starts.load(SeqCst), usize::from(visible_initially));
        assert!(!recorder.live.load(SeqCst));
        assert!(!state.recording());
    }
}

#[test]
fn consent_and_limit_failures_do_not_start_or_reserve_the_backend() {
    let (state, recorder) = fixture();
    let mut invalid = request();
    invalid.consent = false;
    assert_eq!(
        state.video_start("hub", &invalid).unwrap_err().code,
        "consent_required"
    );
    invalid.consent = true;
    invalid.max_duration_ms = Some(120_001);
    assert_eq!(
        state.video_start("hub", &invalid).unwrap_err().code,
        "video_limit_exceeded"
    );
    assert_eq!(recorder.starts.load(SeqCst), 0);
    assert!(!state.recording());
    assert!(!state.keep_visible("hub"));
}

#[test]
fn windows_picker_never_accepts_gdi_identifiers_or_falls_back_to_other_backends() {
    let (state, recorder) = fixture();
    let mut video = request();
    video.source_id = "windows:picker".into();
    assert!(serde_json::to_value(recorder.capabilities())
        .unwrap()
        .get("source_picker")
        .is_none());
    assert_eq!(
        state.video_start("capture", &video).unwrap_err().code,
        "invalid_source"
    );
    recorder.system_picker.store(true, SeqCst);
    for source in [
        "window:bad",
        "screen:0",
        "windows:picker:2",
        "portal:screen",
    ] {
        let mut forged = request();
        forged.source_id = source.into();
        assert_eq!(
            state.video_start("capture", &forged).unwrap_err().code,
            "invalid_source"
        );
    }
    assert_eq!(recorder.starts.load(SeqCst), 0);
    assert_eq!(
        serde_json::to_value(recorder.capabilities()).unwrap()["source_picker"],
        "windows"
    );
    let id = state
        .video_start("capture", &video)
        .unwrap()
        .recording_id
        .unwrap();
    assert_eq!(recorder.starts.load(SeqCst), 1);
    state.video_cancel("capture", &id).unwrap();
    assert!(!state.recording());
}

#[test]
fn destroyed_owner_cleanup_is_retryable_and_cannot_cancel_replacement() {
    let (state, recorder) = fixture();
    let old = state
        .video_start("hub", &request())
        .unwrap()
        .recording_id
        .unwrap();
    assert!(state.video_owner_destroyed("capture").is_none());
    assert!(state.pending_video_discard("hub").is_none());
    let ticket = state.video_owner_destroyed("hub").unwrap();
    assert!(recorder.owner.lock().unwrap().as_ref().unwrap().lost());
    assert_eq!(
        state.video_stop("hub", &old).unwrap_err().code,
        "video_not_recording"
    );
    recorder.cancel_fails.store(true, SeqCst);
    assert_eq!(
        state.discard_abandoned_video(&ticket).unwrap_err().code,
        "backend_busy"
    );
    assert!(state.recording());
    assert!(recorder.live.load(SeqCst));
    state.discard_abandoned_video(&ticket).unwrap();
    assert!(!recorder.live.load(SeqCst));
    let id = state
        .video_start("hub", &request())
        .unwrap()
        .recording_id
        .unwrap();
    state.discard_abandoned_video(&ticket).unwrap();
    assert!(recorder.live.load(SeqCst));
    recorder.cancel_fails.store(true, SeqCst);
    assert_eq!(
        state.video_cancel("hub", &id).unwrap_err().code,
        "backend_busy"
    );
    assert!(state.recording());
    state.video_cancel("hub", &id).unwrap();
    assert!(!state.recording());
}

#[test]
fn failed_start_and_failed_cancel_keep_restart_veto_until_confirmed() {
    let (state, recorder) = fixture();
    recorder.fail.store(true, SeqCst);
    recorder.cancel_fails.store(true, SeqCst);
    assert_eq!(
        state.video_start("hub", &request()).unwrap_err().code,
        "backend_busy"
    );
    assert!(state.recording());
    assert!(state.keep_visible("hub"));
    assert_eq!(
        state.video_start("capture", &request()).unwrap_err().code,
        "video_already_recording"
    );
    assert_eq!(
        state.video_cancel("hub", "stale").unwrap_err().code,
        "video_not_recording"
    );
    assert!(state.pending_video_discard("capture").is_none());
    let ticket = state.pending_video_discard("hub").unwrap();
    state.discard_abandoned_video(&ticket).unwrap();
    assert!(!state.recording());
    assert!(!recorder.live.load(SeqCst));
}
