//! Shared capture state managed by Tauri: capture/video backends, hotkeys, draft store and
//! injectable clock. Backend traits make the engine deterministic/testable without OS APIs.

use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};

use uuid::Uuid;

use super::drafts::DraftStore;
use super::error::{CaptureCommandError, CaptureResult};
use super::hotkey::{HotkeyManager, HotkeyRegistrar, HotkeyStatus, SystemHotkeyRegistrar};
use super::media::{
    self, CaptureBackend, CaptureCapabilities, CaptureSnapshotView, CaptureSourceInfo,
    CaptureThumbnailView, SnapshotRequest, SystemCaptureBackend, ThumbnailRequest, VideoBackend,
    VideoCapabilities, VideoOwner, VideoSourcePicker, VideoStartRequest, VideoStatusView,
};
use super::{format_unix_ms_rfc3339, unix_ms_now};

/// Injectable millisecond clock.
pub type CaptureClock = Arc<dyn Fn() -> u64 + Send + Sync>;

struct VideoSession {
    window: String,
    id: String,
    abandoned: Arc<AtomicBool>,
    phase: VideoPhase,
    cleanup_scheduled: bool,
}

enum VideoPhase {
    Starting,
    Active {
        started_ms: u64,
        limits: VideoCapabilities,
    },
    DiscardPending,
}

impl VideoSession {
    fn owns_active(&self, window: &str, id: &str) -> bool {
        self.window == window && self.id == id && matches!(self.phase, VideoPhase::Active { .. })
    }
}

fn video_not_recording() -> CaptureCommandError {
    CaptureCommandError::new("video_not_recording", "This recording is no longer active.")
}

fn video_busy() -> CaptureCommandError {
    CaptureCommandError::new(
        "video_already_recording",
        "A recording session is already active.",
    )
}

/// Application-managed capture state shared by capture Tauri commands.
pub struct CaptureState {
    backend: Arc<dyn CaptureBackend>,
    video_backend: Arc<dyn VideoBackend>,
    hotkeys: Arc<HotkeyManager>,
    drafts: DraftStore,
    // The UI thread reads or invalidates ownership. Never perform backend
    // work or wait on the source picker while holding this mutex.
    video_session: Mutex<Option<VideoSession>>,
    // A native window and label can survive a WebView reload. A start
    // queued by the previous document must not launch its picker afterwards.
    capture_pages: Mutex<HashMap<String, String>>,
    // Only the blocking command threads serialize native stop, poll and
    // discard. A window can disappear while any of these calls are in flight.
    video_controls: Mutex<()>,
    source_selection: Mutex<u64>,
    now_ms: CaptureClock,
}

impl CaptureState {
    /// Production state: platform capture backends and app-data draft store.
    #[must_use]
    pub fn new(app_data_dir: PathBuf) -> Self {
        Self::with_registrar(app_data_dir, Arc::new(SystemHotkeyRegistrar::new()))
    }

    pub(crate) fn with_registrar(
        app_data_dir: PathBuf,
        registrar: Arc<dyn HotkeyRegistrar>,
    ) -> Self {
        Self::with_parts(
            Arc::new(SystemCaptureBackend),
            #[cfg(target_os = "linux")]
            Arc::new(super::linux::Recorder::default()),
            #[cfg(all(windows, feature = "windows-recording"))]
            Arc::new(atrium_windows_capture::Recorder::default()),
            #[cfg(not(any(target_os = "linux", all(windows, feature = "windows-recording"))))]
            Arc::new(media::UnavailableVideoBackend),
            registrar,
            DraftStore::new(app_data_dir),
            Arc::new(unix_ms_now),
        )
    }

    /// Injected state for tests/future platform backends.
    #[must_use]
    pub fn with_parts(
        backend: Arc<dyn CaptureBackend>,
        video_backend: Arc<dyn VideoBackend>,
        hotkey_registrar: Arc<dyn HotkeyRegistrar>,
        drafts: DraftStore,
        now_ms: CaptureClock,
    ) -> Self {
        Self {
            backend,
            video_backend,
            hotkeys: Arc::new(HotkeyManager::new(hotkey_registrar)),
            drafts,
            video_session: Mutex::new(None),
            capture_pages: Mutex::default(),
            video_controls: Mutex::new(()),
            source_selection: Mutex::new(0),
            now_ms,
        }
    }

    #[must_use]
    pub fn now_ms(&self) -> u64 {
        (self.now_ms)()
    }

    pub(super) fn account_drafts(
        &self,
        desktop: &crate::BackendState,
        owner: &crate::identity::AccountScope,
    ) -> CaptureResult<DraftStore> {
        desktop.authorize_account(owner)?;
        self.drafts.for_owner(owner)
    }

    /// Merged capture + video capabilities.
    #[must_use]
    pub fn capabilities(&self) -> CaptureCapabilities {
        let mut capabilities = self.backend.capabilities();
        capabilities.video = self.video_backend.capabilities();
        capabilities.backend = self.backend.backend_name().to_string();
        capabilities.platform = self.backend.platform().to_string();
        capabilities
    }

    /// Lists validated capture sources from the backend.
    pub fn list_sources(&self) -> CaptureResult<Vec<CaptureSourceInfo>> {
        let sources = self.backend.list_sources()?;
        for source in &sources {
            media::validate_source_info(source)?;
        }
        Ok(sources)
    }

    /// Captures a frozen screenshot and returns a WebView view with PNG data URL.
    pub fn capture_snapshot(
        &self,
        request: &SnapshotRequest,
    ) -> CaptureResult<CaptureSnapshotView> {
        self.capture_snapshot_with(request, || Ok(()))
    }

    fn select_source(&self) -> CaptureResult<MutexGuard<'_, u64>> {
        let mut generation = match self.source_selection.try_lock() {
            Ok(guard) => guard,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(TryLockError::WouldBlock) => {
                return Err(CaptureCommandError::new(
                    "capture_busy",
                    "Another capture is choosing a source.",
                ))
            }
        };
        *generation = generation.wrapping_add(1);
        Ok(generation)
    }

    /// Reserve the picker before hiding the invoking window. Keep this
    /// reservation through restoration, including unwinding a failed capture.
    pub(super) fn capture_snapshot_with<T>(
        &self,
        request: &SnapshotRequest,
        prepare: impl FnOnce() -> CaptureResult<T>,
    ) -> CaptureResult<CaptureSnapshotView> {
        media::validate_snapshot_request(request)?;
        let _selection = self.select_source()?;
        if self.recording() {
            return Err(video_busy());
        }
        let _restore = prepare()?;
        let image = self.backend.capture_snapshot(request)?;
        image.validate()?;
        if image.mode != request.mode
            || (request.source_id.is_some() && image.source_id != request.source_id)
        {
            return Err(CaptureCommandError::new(
                "invalid_source",
                "Snapshot source or mode changed during capture.",
            ));
        }
        let id = Uuid::new_v4().to_string();
        let captured_at = format_unix_ms_rfc3339(self.now_ms());
        image.to_view(id, captured_at)
    }

    /// Captures a bounded live thumbnail for a specific screen/window source.
    pub fn capture_thumbnail(
        &self,
        request: &ThumbnailRequest,
    ) -> CaptureResult<CaptureThumbnailView> {
        media::validate_thumbnail_request(request)?;
        let thumbnail = self.backend.capture_thumbnail(request)?;
        thumbnail.validate()?;
        if thumbnail.source_id != request.source_id {
            return Err(CaptureCommandError::new(
                "invalid_capture",
                "Thumbnail source does not match the request.",
            ));
        }
        let captured_at = format_unix_ms_rfc3339(self.now_ms());
        thumbnail.to_view(captured_at)
    }

    /// Blocks desktop restart while the native backend owns a recording session.
    #[must_use]
    pub fn recording(&self) -> bool {
        self.video_session
            .try_lock()
            .map_or(true, |session| session.is_some())
    }

    /// Keep stop/cancel accessible. Never wait for the portal on the GTK thread.
    pub fn keep_visible(&self, label: &str) -> bool {
        self.video_session.try_lock().map_or(true, |s| {
            s.as_ref().is_some_and(|session| session.window == label)
        })
    }

    fn lock_video_controls(&self) -> MutexGuard<'_, ()> {
        self.video_controls
            .lock()
            .unwrap_or_else(|p| p.into_inner())
    }

    /// A window can collect only its own recording after the native timer
    /// ends, including when its JavaScript timers were throttled.
    pub fn video_finished(&self, window: &str, recording_id: &str) -> CaptureResult<bool> {
        let _controls = self.lock_video_controls();
        let guard = self.video_session.lock().unwrap_or_else(|p| p.into_inner());
        guard
            .as_ref()
            .filter(|s| s.owns_active(window, recording_id))
            .ok_or_else(video_not_recording)?;
        drop(guard);
        Ok(self.video_backend.finished())
    }

    /// Starts an explicit, consented, bounded recording session.
    pub fn video_start(
        &self,
        window: &str,
        request: &VideoStartRequest,
    ) -> CaptureResult<VideoStatusView> {
        self.video_start_checked(window, request, || true)
    }

    /// The native command can check its original window handle after leaving
    /// the work queue and again after the picker. Never call GTK under the lock.
    pub fn video_start_checked(
        &self,
        window: &str,
        request: &VideoStartRequest,
        owner_visible: impl Fn() -> bool,
    ) -> CaptureResult<VideoStatusView> {
        self.video_start_owned(window, request, VideoOwner::default(), owner_visible)
    }

    pub(super) fn video_start_owned(
        &self,
        window: &str,
        request: &VideoStartRequest,
        owner: VideoOwner,
        owner_visible: impl Fn() -> bool,
    ) -> CaptureResult<VideoStatusView> {
        if !request.consent {
            return Err(CaptureCommandError::new(
                "consent_required",
                "Recording requires explicit consent.",
            ));
        }
        media::validate_source_id(&request.source_id)?;
        let id = Uuid::new_v4().to_string();
        {
            let _selection = self.select_source()?;
            let mut slot = self.video_session.lock().unwrap_or_else(|p| p.into_inner());
            if slot.is_some() {
                return Err(video_busy());
            }
            *slot = Some(VideoSession {
                window: window.to_owned(),
                id: id.clone(),
                abandoned: owner.abandoned.clone(),
                phase: VideoPhase::Starting,
                cleanup_scheduled: false,
            });
        }

        // Even capability discovery can call the portal. Only this starter can
        // release the reservation; owner destruction merely marks it abandoned.
        let mut attempted = false;
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            let limits = self.video_limits(request)?;
            if owner.lost() || !owner_visible() {
                return Err(video_not_recording());
            }
            attempted = true;
            self.video_backend.start_owned(request, owner)?;
            if !owner_visible() {
                return Err(video_not_recording());
            }
            // The picker precedes native sharing. Waiting for the first frame
            // may consume part of the allowed time after sharing begins.
            let remaining_ms = self.video_backend.remaining().map(|left| {
                u64::try_from(left.as_millis())
                    .unwrap_or(u64::MAX)
                    .min(limits.max_duration_ms)
            });
            let elapsed = remaining_ms.map_or(0, |left| limits.max_duration_ms - left);
            let started_ms = self.now_ms().saturating_sub(elapsed);
            Ok((started_ms, limits, remaining_ms))
        }))
        .unwrap_or_else(|_| {
            Err(CaptureCommandError::new(
                "capture_failed",
                "Recording could not start.",
            ))
        });

        let mut slot = self.video_session.lock().unwrap_or_else(|p| p.into_inner());
        let session = slot
            .as_mut()
            .filter(|s| s.id == id)
            .ok_or_else(video_not_recording)?;
        let error = match outcome {
            Ok((started_ms, limits, remaining_ms))
                if matches!(session.phase, VideoPhase::Starting)
                    && !session.abandoned.load(Ordering::Acquire) =>
            {
                let max_duration_ms = limits.max_duration_ms;
                session.phase = VideoPhase::Active { started_ms, limits };
                return Ok(VideoStatusView {
                    recording: true,
                    recording_id: Some(id),
                    started_at_ms: Some(started_ms),
                    max_duration_ms,
                    remaining_ms,
                });
            }
            Ok(_) => video_not_recording(),
            Err(error) => error,
        };
        if attempted {
            session.abandoned.store(true, Ordering::Release);
            session.phase = VideoPhase::DiscardPending;
            drop(slot);
            self.discard_abandoned_video(&id)?;
        } else {
            *slot = None;
        }
        Err(error)
    }

    fn video_limits(&self, request: &VideoStartRequest) -> CaptureResult<VideoCapabilities> {
        let caps = self.video_backend.capabilities();
        if !caps.available {
            return Err(CaptureCommandError::new(
                "video_capture_unavailable",
                "Video recording is unavailable on this build.",
            ));
        }
        if (caps.source_picker == Some(VideoSourcePicker::Windows))
            != (request.source_id == "windows:picker")
        {
            return Err(CaptureCommandError::new(
                "invalid_source",
                "The source does not match the recording backend.",
            ));
        }
        let width = request.width.unwrap_or(caps.max_width);
        let height = request.height.unwrap_or(caps.max_height);
        let fps = request.fps.unwrap_or(caps.max_fps);
        let max_duration_ms = request.max_duration_ms.unwrap_or(caps.max_duration_ms);
        if width == 0
            || height == 0
            || width > caps.max_width
            || height > caps.max_height
            || fps == 0
            || fps > caps.max_fps
            || max_duration_ms == 0
            || max_duration_ms > caps.max_duration_ms
        {
            return Err(CaptureCommandError::new(
                "video_limit_exceeded",
                "Recording settings exceed the allowed caps.",
            ));
        }
        Ok(VideoCapabilities {
            max_width: width,
            max_height: height,
            max_fps: fps,
            max_duration_ms,
            ..caps
        })
    }

    pub(super) fn page_id(&self, window: &str) -> String {
        self.capture_pages
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .entry(window.to_owned())
            .or_insert_with(|| Uuid::new_v4().to_string())
            .clone()
    }

    pub(super) fn current_page(&self, window: &str, page_id: &str) -> bool {
        self.capture_pages
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(window)
            .is_some_and(|id| id == page_id)
    }

    /// Native window destruction or document replacement. Invalidate queued
    /// starts before the window label can be reused, then mark the owner lost.
    pub fn video_owner_destroyed(&self, window: &str) -> Option<String> {
        self.capture_pages
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(window);
        self.abandon_video(window, None)
    }

    /// Only the native lifecycle can abandon a pending picker by label.
    /// A page leaving the same window must present its exact active session ID.
    pub(super) fn abandon_video(&self, window: &str, recording_id: Option<&str>) -> Option<String> {
        let mut slot = self.video_session.lock().unwrap_or_else(|p| p.into_inner());
        let session = slot.as_mut().filter(|s| s.window == window)?;
        if recording_id.is_some_and(|id| !session.owns_active(window, id)) {
            return None;
        }
        session.abandoned.store(true, Ordering::Release);
        if matches!(session.phase, VideoPhase::Starting) {
            return None;
        }
        session.phase = VideoPhase::DiscardPending;
        Some(session.id.clone())
    }

    /// Destruction, page unload and a failed start can all observe the same
    /// ticket. Exactly one task owns the retry timer until release.
    pub(super) fn schedule_video_cleanup(&self, id: &str) -> bool {
        let mut slot = self.video_session.lock().unwrap_or_else(|p| p.into_inner());
        let Some(session) = slot.as_mut().filter(|s| {
            s.id == id && matches!(s.phase, VideoPhase::DiscardPending) && !s.cleanup_scheduled
        }) else {
            return false;
        };
        session.cleanup_scheduled = true;
        true
    }

    /// Native cleanup after a failed start has no recording ID in the UI.
    /// Never issue a discard ticket for a live or starting session.
    pub fn pending_video_discard(&self, window: &str) -> Option<String> {
        self.video_session
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
            .filter(|s| s.window == window && matches!(s.phase, VideoPhase::DiscardPending))
            .map(|s| s.id.clone())
    }

    /// A delayed cleanup or retry cannot discard a replacement recording.
    pub fn discard_abandoned_video(&self, id: &str) -> CaptureResult<()> {
        let _controls = self.lock_video_controls();
        let pending = self
            .video_session
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
            .is_some_and(|s| s.id == id && matches!(s.phase, VideoPhase::DiscardPending));
        if pending {
            self.cancel_backend()?;
            self.release_video(id);
        }
        Ok(())
    }

    /// Return whether the original owner may still receive the result.
    fn release_video(&self, id: &str) -> bool {
        let mut slot = self.video_session.lock().unwrap_or_else(|p| p.into_inner());
        slot.take_if(|s| s.id == id)
            .is_some_and(|s| matches!(s.phase, VideoPhase::Active { .. }))
    }

    /// Keep ownership and the restart veto until the backend confirms shutdown.
    fn cancel_backend(&self) -> CaptureResult<()> {
        match self.video_backend.cancel() {
            Err(error) if error.code == "video_not_recording" => Ok(()),
            result => result,
        }
    }

    /// A delayed command, even from the same window, must never receive newer media.
    pub fn video_stop(
        &self,
        window: &str,
        recording_id: &str,
    ) -> CaptureResult<media::CaptureVideoResultView> {
        let controls = self.lock_video_controls();
        let guard = self
            .video_session
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let session = guard
            .as_ref()
            .filter(|session| session.owns_active(window, recording_id))
            .ok_or_else(video_not_recording)?;
        let VideoPhase::Active { started_ms, limits } = &session.phase else {
            return Err(video_not_recording());
        };
        let (started_ms, limits) = (*started_ms, limits.clone());
        drop(guard);
        let elapsed = self.now_ms().saturating_sub(started_ms);
        if elapsed > limits.max_duration_ms && !self.video_backend.finished() {
            self.cancel_backend()?;
            self.release_video(recording_id);
            return Err(CaptureCommandError::new(
                "video_duration_exceeded",
                "Recording reached the maximum duration.",
            )
            .after_recording());
        }
        let result = match self.video_backend.stop() {
            Ok(video) => video,
            Err(error) => {
                if error.code == "video_duration_exceeded" {
                    self.cancel_backend()?;
                    self.release_video(recording_id);
                    return Err(error.after_recording());
                } else if error.code == "video_not_recording" || error.recording_ended {
                    self.release_video(recording_id);
                }
                return Err(error);
            }
        };
        // Validate the returned media against the settings the user accepted,
        // even if the device reports more generous capabilities later.
        if !self.release_video(recording_id) {
            return Err(video_not_recording());
        }
        drop(controls);
        result
            .to_view(&limits)
            .map_err(CaptureCommandError::after_recording)
    }

    /// Cancels the active recording (idempotent when idle).
    pub fn video_cancel(&self, window: &str, recording_id: &str) -> CaptureResult<VideoStatusView> {
        let controls = self.lock_video_controls();
        let guard = self
            .video_session
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let active = guard.is_some();
        if guard
            .as_ref()
            .is_some_and(|s| !s.owns_active(window, recording_id))
        {
            return Err(video_not_recording());
        }
        drop(guard);
        if active {
            self.cancel_backend()?;
            self.release_video(recording_id);
        }
        drop(controls);
        Ok(VideoStatusView {
            recording: false,
            recording_id: None,
            started_at_ms: None,
            max_duration_ms: self.video_backend.capabilities().max_duration_ms,
            remaining_ms: None,
        })
    }

    #[must_use]
    pub fn hotkey_status(&self) -> HotkeyStatus {
        self.hotkeys.status()
    }

    pub fn hotkey_register(&self, accelerator: &str) -> CaptureResult<HotkeyStatus> {
        self.hotkeys.register(accelerator)
    }

    pub fn hotkey_unregister(&self) -> CaptureResult<HotkeyStatus> {
        self.hotkeys.unregister()
    }

    pub(crate) fn shutdown_hotkeys(&self) {
        self.hotkeys.shutdown();
    }

    #[cfg(any(windows, test))]
    pub(crate) fn hotkey_press(
        &self,
        key: &super::hotkey::Registration,
    ) -> Option<(super::hotkey::Press, u64)> {
        let generation = self.source_selection.try_lock().ok()?;
        if self.recording() {
            return None;
        }
        Some((self.hotkeys.press(key)?, *generation))
    }

    #[cfg(any(windows, test))]
    pub(crate) fn present_hotkey(
        &self,
        (press, generation): (super::hotkey::Press, u64),
        open: impl FnOnce(),
    ) {
        // Keep new pickers out until presentation completes. Selection only
        // ever uses try_lock; no video or manager mutex spans native UI work.
        let Ok(current) = self.source_selection.try_lock() else {
            return;
        };
        if generation == *current && !self.recording() && self.hotkeys.accepts(&press) {
            open();
        }
    }
}

#[cfg(test)]
mod hotkey_tests {
    use super::super::hotkey::Registration;
    use super::*;

    #[derive(Default)]
    struct Fake(Mutex<Vec<Registration>>, Mutex<Vec<String>>);

    impl HotkeyRegistrar for Fake {
        fn backend_name(&self) -> &str {
            "fake"
        }
        fn register(&self, _: &str) -> CaptureResult<()> {
            unreachable!()
        }
        fn register_bound(&self, _: &str, registration: Registration) -> CaptureResult<()> {
            self.0.lock().unwrap().push(registration);
            Ok(())
        }
        fn unregister(&self, chord: &str) -> CaptureResult<()> {
            self.1.lock().unwrap().push(chord.to_owned());
            Ok(())
        }
    }

    fn fixture() -> (CaptureState, Arc<Fake>) {
        let fake = Arc::new(Fake::default());
        let state = CaptureState::with_parts(
            Arc::new(SystemCaptureBackend),
            Arc::new(media::UnavailableVideoBackend),
            fake.clone(),
            DraftStore::new(PathBuf::new()),
            Arc::new(|| 0),
        );
        assert!(fake.0.lock().unwrap().is_empty());
        (state, fake)
    }

    #[test]
    fn hotkey_exit_revokes_queued_press_and_releases_once() {
        let (state, fake) = fixture();
        state.hotkey_register("Alt+F8").unwrap();
        let key = fake.0.lock().unwrap()[0].clone();
        let queued = state.hotkey_press(&key).unwrap();
        state.shutdown_hotkeys();
        state.shutdown_hotkeys();
        state.present_hotkey(queued, || panic!("opened after exit"));
        assert!(state.hotkey_press(&key).is_none());
        assert!(state.hotkey_register("Alt+F8").is_err());
        assert_eq!(state.hotkey_status().accelerator, None);
        assert_eq!(*fake.1.lock().unwrap(), ["Alt+F8"]);
    }

    #[test]
    fn hotkey_only_current_opt_in_can_present_once() {
        let (state, fake) = fixture();
        let mut opened = 0;
        state.hotkey_register("Ctrl+Shift+4").unwrap();
        state.hotkey_register("ctrl+shift+4").unwrap();
        assert_eq!(fake.0.lock().unwrap().len(), 1);
        let first = fake.0.lock().unwrap()[0].clone();
        let queued = state.hotkey_press(&first).unwrap();
        assert!(state.hotkey_press(&first).is_none());
        state.hotkey_unregister().unwrap();
        state.hotkey_register("Ctrl+Shift+4").unwrap();
        state.present_hotkey(queued, || opened += 1);
        assert!(state.hotkey_press(&first).is_none());
        let second = fake.0.lock().unwrap()[1].clone();
        let queued = state.hotkey_press(&second).unwrap();
        state.hotkey_register("Alt+F8").unwrap();
        state.present_hotkey(queued, || opened += 1);
        assert_eq!(opened, 0);
        let current = fake.0.lock().unwrap()[2].clone();
        state.present_hotkey(state.hotkey_press(&current).unwrap(), || opened += 1);
        assert_eq!(opened, 1);
    }

    #[test]
    fn hotkey_drops_busy_and_intervening_sessions() {
        let (state, fake) = fixture();
        state.hotkey_register("Alt+F8").unwrap();
        let key = fake.0.lock().unwrap()[0].clone();
        let selection = state.select_source().unwrap();
        std::thread::scope(|s| {
            s.spawn(|| assert!(state.hotkey_press(&key).is_none()));
        });
        drop(selection);
        let queued = state.hotkey_press(&key).unwrap();
        drop(state.select_source().unwrap());
        state.present_hotkey(queued, || panic!("stale"));
        state.present_hotkey(state.hotkey_press(&key).unwrap(), || {
            assert_eq!(state.select_source().unwrap_err().code, "capture_busy");
        });
        let queued = state.hotkey_press(&key).unwrap();
        *state.video_session.lock().unwrap() = Some(VideoSession {
            window: "hub".into(),
            id: "session".into(),
            abandoned: Arc::default(),
            phase: VideoPhase::Starting,
            cleanup_scheduled: false,
        });
        state.present_hotkey(queued, || panic!("busy"));
        assert!(state.hotkey_press(&key).is_none());
        assert!(state.keep_visible("hub"));
    }
}
