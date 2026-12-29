//! Shared capture state managed by Tauri: capture/video backends, hotkeys, draft store and
//! injectable clock. Backend traits make the engine deterministic/testable without OS APIs.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use uuid::Uuid;

use super::drafts::DraftStore;
use super::error::{CaptureCommandError, CaptureResult};
use super::hotkey::{HotkeyManager, HotkeyRegistrar, HotkeyStatus, SystemHotkeyRegistrar};
use super::media::{
    self, CaptureBackend, CaptureCapabilities, CaptureSnapshotView, CaptureSourceInfo,
    CaptureThumbnailView, SnapshotRequest, SystemCaptureBackend, ThumbnailRequest, VideoBackend,
    VideoCapabilities, VideoStartRequest, VideoStatusView,
};
use super::{format_unix_ms_rfc3339, unix_ms_now};

/// Injectable millisecond clock.
pub type CaptureClock = Arc<dyn Fn() -> u64 + Send + Sync>;

struct VideoSession {
    window: String,
    id: String,
    started_ms: u64,
    limits: VideoCapabilities,
}

fn video_not_recording() -> CaptureCommandError {
    CaptureCommandError::new("video_not_recording", "This recording is no longer active.")
}

/// Application-managed capture state shared by capture Tauri commands.
pub struct CaptureState {
    backend: Arc<dyn CaptureBackend>,
    video_backend: Arc<dyn VideoBackend>,
    hotkeys: HotkeyManager,
    drafts: DraftStore,
    video_session: Mutex<Option<VideoSession>>,
    now_ms: CaptureClock,
}

impl CaptureState {
    /// Production state: platform capture backends and app-data draft store.
    #[must_use]
    pub fn new(app_data_dir: PathBuf) -> Self {
        Self::with_parts(
            Arc::new(SystemCaptureBackend),
            #[cfg(target_os = "linux")]
            Arc::new(super::linux::Recorder::default()),
            #[cfg(not(target_os = "linux"))]
            Arc::new(media::UnavailableVideoBackend),
            Arc::new(SystemHotkeyRegistrar::new()),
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
            hotkeys: HotkeyManager::new(hotkey_registrar),
            drafts,
            video_session: Mutex::new(None),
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
        media::validate_snapshot_request(request)?;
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
    pub(crate) fn keep_visible(&self, label: &str) -> bool {
        self.video_session.try_lock().map_or(true, |s| {
            s.as_ref().is_some_and(|session| session.window == label)
        })
    }

    /// A window can collect only its own recording after the native timer
    /// ends, including when its JavaScript timers were throttled.
    pub fn video_finished(&self, window: &str, recording_id: &str) -> CaptureResult<bool> {
        let guard = self.video_session.lock().unwrap_or_else(|p| p.into_inner());
        guard
            .as_ref()
            .filter(|s| s.window == window && s.id == recording_id)
            .ok_or_else(video_not_recording)?;
        Ok(self.video_backend.finished())
    }

    /// Starts an explicit, consented, bounded recording session.
    pub fn video_start(
        &self,
        window: &str,
        request: &VideoStartRequest,
    ) -> CaptureResult<VideoStatusView> {
        if !request.consent {
            return Err(CaptureCommandError::new(
                "consent_required",
                "Recording requires explicit consent.",
            ));
        }
        media::validate_source_id(&request.source_id)?;
        let caps = self.video_backend.capabilities();
        if !caps.available {
            return Err(CaptureCommandError::new(
                "video_capture_unavailable",
                "Video recording is unavailable on this build.",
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
        let mut guard = self
            .video_session
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.is_some() {
            return Err(CaptureCommandError::new(
                "video_already_recording",
                "A recording session is already active.",
            ));
        }
        self.video_backend.start(request)?;
        // Time spent choosing a source is not part of the recording.
        let started_ms = self.now_ms();
        let id = Uuid::new_v4().to_string();
        *guard = Some(VideoSession {
            window: window.to_owned(),
            id: id.clone(),
            started_ms,
            limits: VideoCapabilities {
                max_width: width,
                max_height: height,
                max_fps: fps,
                max_duration_ms,
                ..caps
            },
        });
        Ok(VideoStatusView {
            recording: true,
            recording_id: Some(id),
            started_at_ms: Some(started_ms),
            max_duration_ms,
        })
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
        let mut guard = self
            .video_session
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let session = guard
            .as_ref()
            .filter(|session| session.window == window && session.id == recording_id)
            .ok_or_else(video_not_recording)?;
        let elapsed = self.now_ms().saturating_sub(session.started_ms);
        if elapsed > session.limits.max_duration_ms && !self.video_backend.finished() {
            self.cancel_backend()?;
            *guard = None;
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
                    *guard = None;
                    return Err(error.after_recording());
                } else if error.code == "video_not_recording" || error.recording_ended {
                    *guard = None;
                }
                return Err(error);
            }
        };
        // Validate the returned media against the settings the user accepted,
        // even if the device reports more generous capabilities later.
        let limits = session.limits.clone();
        *guard = None;
        drop(guard);
        result
            .to_view(&limits)
            .map_err(CaptureCommandError::after_recording)
    }

    /// Cancels the active recording (idempotent when idle).
    pub fn video_cancel(&self, window: &str, recording_id: &str) -> CaptureResult<VideoStatusView> {
        let mut guard = self
            .video_session
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(session) = guard.as_ref() {
            if session.window != window || session.id != recording_id {
                return Err(video_not_recording());
            }
            self.cancel_backend()?;
            *guard = None;
        }
        Ok(VideoStatusView {
            recording: false,
            recording_id: None,
            started_at_ms: None,
            max_duration_ms: self.video_backend.capabilities().max_duration_ms,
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
}
