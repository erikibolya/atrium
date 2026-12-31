//! Opt-in Windows recorder. Keep the Tauri window reference inside native
//! code and hand a single use of its dispatcher to the system picker.

use super::{
    media::{
        CapturedVideo, VideoBackend, VideoCapabilities, VideoOwner, VideoSourcePicker,
        VideoStartRequest,
    },
    CaptureCommandError, CaptureResult,
};
use atrium_windows_capture::{
    Error, PickerRequest, Recorder, Settings, MAX_BYTES, MAX_DURATION_MS, MAX_FPS, MAX_HEIGHT,
    MAX_WIDTH,
};
use tauri::{Runtime, WebviewWindow};

pub(super) type Dispatch = Box<dyn FnOnce(PickerRequest) -> Result<(), Error> + Send>;

pub(super) fn for_window<R: Runtime>(window: WebviewWindow<R>) -> VideoOwner {
    VideoOwner {
        picker: Some(Box::new(move |request| {
            // Resolve the original window, never a new window looked up by label.
            let handle = window.hwnd().map_err(|_| Error::Cancelled)?.0 as isize;
            let owner = window.clone();
            window
                .run_on_main_thread(move || {
                    if owner.hwnd().is_ok_and(|hwnd| hwnd.0 as isize == handle)
                        && owner.is_visible().unwrap_or(false)
                    {
                        request.present(handle);
                    }
                })
                .map_err(|_| Error::Cancelled)
        })),
        ..VideoOwner::default()
    }
}

fn failure(error: Error) -> CaptureCommandError {
    let (code, message) = match error {
        Error::Unavailable => ("video_capture_unavailable", "Recording is unavailable."),
        Error::Cancelled => ("capture_cancelled", "Video source selection was cancelled."),
        Error::Timeout => ("capture_timeout", "Recording timed out."),
        Error::SourceLost => ("invalid_source", "The video source changed or closed."),
        Error::InvalidSettings | Error::TooLarge => {
            ("video_limit_exceeded", "Recording limit exceeded.")
        }
        Error::Busy => ("capture_busy", "Recording shutdown is still pending."),
        Error::Failed | Error::InsecureStorage => ("capture_failed", "Recording failed."),
    };
    CaptureCommandError::new(code, message).with_retryable(error == Error::Busy)
}

impl VideoBackend for Recorder {
    fn backend_name(&self) -> &str {
        "windows-graphics-capture"
    }

    fn capabilities(&self) -> VideoCapabilities {
        let available = Recorder::supported();
        VideoCapabilities {
            available,
            source_picker: available.then_some(VideoSourcePicker::Windows),
            max_duration_ms: MAX_DURATION_MS,
            max_width: MAX_WIDTH,
            max_height: MAX_HEIGHT,
            max_fps: MAX_FPS,
            max_bytes: MAX_BYTES as u64,
        }
    }

    fn start(&self, _request: &VideoStartRequest) -> CaptureResult<()> {
        // A label alone never authorizes a native system dialog.
        Err(failure(Error::Cancelled))
    }

    fn start_owned(&self, request: &VideoStartRequest, owner: VideoOwner) -> CaptureResult<()> {
        let settings = Settings::new(
            &request.source_id,
            request.consent,
            (
                request.width.unwrap_or(MAX_WIDTH),
                request.height.unwrap_or(MAX_HEIGHT),
            ),
            request.fps.unwrap_or(MAX_FPS),
            request.max_duration_ms.unwrap_or(MAX_DURATION_MS),
        )
        .map_err(failure)?;
        let picker = owner.picker.ok_or_else(|| failure(Error::Cancelled))?;
        Recorder::start(self, settings, owner.abandoned, picker).map_err(failure)
    }

    fn stop(&self) -> CaptureResult<CapturedVideo> {
        let clip = Recorder::stop(self).map_err(|error| {
            if error == Error::Busy {
                failure(error)
            } else {
                failure(error).after_recording()
            }
        })?;
        Ok(CapturedVideo {
            mime: "video/mp4".to_owned(),
            bytes: clip.bytes,
            width: clip.width,
            height: clip.height,
            duration_ms: clip.duration_ms,
            fps: f64::from(clip.fps),
            frame_count: Some(clip.frame_count),
        })
    }

    fn cancel(&self) -> CaptureResult<()> {
        Recorder::cancel(self).map_err(failure)
    }

    fn finished(&self) -> bool {
        Recorder::finished(self)
    }

    fn remaining(&self) -> Option<std::time::Duration> {
        Recorder::remaining(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absent_dispatcher_stale_owner_and_invalid_sources_do_not_open_a_picker() {
        let recorder = Recorder::default();
        let mut request = VideoStartRequest {
            consent: true,
            source_id: "windows:picker".into(),
            width: None,
            height: None,
            fps: None,
            max_duration_ms: None,
        };
        assert_eq!(
            VideoBackend::start(&recorder, &request).unwrap_err().code,
            "capture_cancelled"
        );
        assert_eq!(
            recorder
                .start_owned(&request, VideoOwner::default())
                .unwrap_err()
                .code,
            "capture_cancelled"
        );
        let owner = || VideoOwner {
            picker: Some(Box::new(|_| panic!("unexpected dispatcher"))),
            ..VideoOwner::default()
        };
        let gone = owner();
        gone.abandoned
            .store(true, std::sync::atomic::Ordering::Release);
        assert_eq!(
            recorder.start_owned(&request, gone).unwrap_err().code,
            "capture_cancelled"
        );
        request.source_id = "window:abc".into();
        assert_eq!(
            recorder.start_owned(&request, owner()).unwrap_err().code,
            "video_limit_exceeded"
        );
        assert!(!recorder.finished());
        assert!(failure(Error::Busy).retryable);
        assert!(!failure(Error::Busy).recording_ended);
    }
}
