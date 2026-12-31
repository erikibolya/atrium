//! A single consented, silent VP8 stream. Keep the WebM seekable for frame
//! notes, but never put recordings on disk or send paths into the WebView.

use std::fs::File;
use std::io::Read;
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use gst::prelude::*;
use rustix::fs::{memfd_create, MemfdFlags};

use super::super::media::{
    video_capabilities_unavailable, CapturedVideo, VideoBackend, VideoCapabilities, VideoOwner,
    VideoStartRequest,
};
use super::{
    failed, plugins, sources, unavailable, CaptureCommandError, CaptureResult, Frame, Input,
    Pipeline, Source, SourceType,
};

const MAX_BYTES: u64 = 64 * 1024 * 1024;
const VIDEO_PLUGINS: &[&str] = &[
    "appsrc",
    "videoconvertscale",
    "capsfilter",
    "vp8enc",
    "webmmux",
    "filesink",
    // The editor must also be able to open the result. WebKitGTK builds
    // an audio sink when initializing playback, even for a silent track.
    "matroskademux",
    "vp8dec",
    "autoaudiosink",
];

fn limits() -> VideoCapabilities {
    VideoCapabilities {
        max_bytes: MAX_BYTES,
        ..video_capabilities_unavailable()
    }
}

fn not_recording() -> CaptureCommandError {
    CaptureCommandError::new("video_not_recording", "This recording is no longer active.")
}

fn too_large() -> CaptureCommandError {
    CaptureCommandError::new("payload_too_large", "Recording exceeded the size limit.")
}

struct Settings {
    width: u32,
    height: u32,
    fps: u32,
    duration: Duration,
}

impl Settings {
    fn new(request: &VideoStartRequest) -> CaptureResult<Self> {
        let caps = limits();
        let width = request.width.unwrap_or(caps.max_width);
        let height = request.height.unwrap_or(caps.max_height);
        let fps = request.fps.unwrap_or(caps.max_fps);
        let ms = request.max_duration_ms.unwrap_or(caps.max_duration_ms);
        if !(2..=caps.max_width).contains(&width)
            || !(2..=caps.max_height).contains(&height)
            || !(1..=caps.max_fps).contains(&fps)
            || !(1..=caps.max_duration_ms).contains(&ms)
            || ms * u64::from(fps) < 1000
        {
            return Err(CaptureCommandError::new(
                "video_limit_exceeded",
                "Invalid recording limits.",
            ));
        }
        Ok(Self {
            width,
            height,
            fps,
            duration: Duration::from_millis(ms),
        })
    }

    fn size(&self, frame: &Frame) -> (u32, u32) {
        let scale = (self.width as f64 / frame.width as f64)
            .min(self.height as f64 / frame.height as f64)
            .min(1.0);
        let even = |n: u32| ((n as f64 * scale) as u32 & !1).max(2);
        (even(frame.width), even(frame.height))
    }
}

struct Encoder {
    pipeline: Pipeline,
    source: gst_app::AppSrc,
    file: File,
    size: (u32, u32),
    fps: u32,
    count: u64,
    duration: gst::ClockTime,
}

impl Encoder {
    fn start(settings: &Settings, frame: &Frame) -> CaptureResult<Self> {
        let file =
            File::from(memfd_create("atrium-capture", MemfdFlags::CLOEXEC).map_err(|_| failed())?);
        let (width, height) = settings.size(frame);
        let caps = |format: &str, w: u32, h: u32| {
            gst::Caps::builder("video/x-raw")
                .field("format", format)
                .field("width", w as i32)
                .field("height", h as i32)
                .field("pixel-aspect-ratio", gst::Fraction::new(1, 1))
                .field("framerate", gst::Fraction::new(settings.fps as i32, 1))
                .build()
        };
        let source = gst_app::AppSrc::builder()
            .caps(&caps("BGRx", frame.width, frame.height))
            .format(gst::Format::Time)
            .max_buffers(2)
            .block(false)
            .build();
        let scale = gst::ElementFactory::make("videoconvertscale")
            .build()
            .map_err(|_| unavailable())?;
        let filter = gst::ElementFactory::make("capsfilter")
            .property("caps", caps("I420", width, height))
            .build()
            .map_err(|_| unavailable())?;
        let codec = gst::ElementFactory::make("vp8enc")
            .property("deadline", 1i64)
            .property("threads", 4i32)
            .property("cpu-used", 8i32)
            .property("lag-in-frames", 0i32)
            .property("target-bitrate", 3_000_000i32)
            .property("keyframe-max-dist", settings.fps as i32 * 2)
            .build()
            .map_err(|_| unavailable())?;
        let mux = gst::ElementFactory::make("webmmux")
            .build()
            .map_err(|_| unavailable())?;
        let sink = gst::ElementFactory::make("filesink")
            .property("location", format!("/proc/self/fd/{}", file.as_raw_fd()))
            .property("sync", false)
            .build()
            .map_err(|_| unavailable())?;
        let pipeline =
            Pipeline::play(&[source.upcast_ref(), &scale, &filter, &codec, &mux, &sink])?;
        Ok(Self {
            pipeline,
            source,
            file,
            size: (width, height),
            fps: settings.fps,
            count: 0,
            duration: gst::ClockTime::ZERO,
        })
    }

    fn push(&mut self, frame: &gst::Buffer, index: u64) -> CaptureResult<()> {
        if self.pipeline.error() {
            return Err(failed());
        }
        if self.file.metadata().map_err(|_| failed())?.len() > MAX_BYTES {
            return Err(too_large());
        }
        // Never block the capture deadline or grow an unbounded queue on a
        // slow encoder. Keep elapsed time even when dropping a frame.
        if self.source.current_level_buffers() >= 2 {
            return Ok(());
        }
        let timestamp = |i| gst::ClockTime::from_nseconds(i * 1_000_000_000 / u64::from(self.fps));
        let mut buffer = frame.clone();
        let start = timestamp(index);
        self.duration = timestamp(index + 1);
        buffer.make_mut().set_pts(start);
        buffer.make_mut().set_duration(self.duration - start);
        self.source.push_buffer(buffer).map_err(|_| failed())?;
        self.count += 1;
        Ok(())
    }

    fn finish(self) -> CaptureResult<CapturedVideo> {
        self.source.end_of_stream().map_err(|_| failed())?;
        let message = self
            .pipeline
            .0
            .bus()
            .ok_or_else(failed)?
            .timed_pop_filtered(
                gst::ClockTime::from_seconds(8),
                &[gst::MessageType::Eos, gst::MessageType::Error],
            )
            .ok_or_else(failed)?;
        if message.type_() != gst::MessageType::Eos {
            return Err(failed());
        }
        drop(self.pipeline);
        let mut bytes = Vec::new();
        self.file
            .take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| failed())?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(too_large());
        }
        let video = CapturedVideo {
            mime: "video/webm".into(),
            bytes,
            width: self.size.0,
            height: self.size.1,
            duration_ms: self.duration.mseconds(),
            fps: self.fps.into(),
            frame_count: Some(self.count),
        };
        video.validate(&limits())?;
        Ok(video)
    }
}

enum Control {
    Stop,
    Discard,
}

pub(super) struct Startup {
    duration: Duration,
    cancelled: Arc<AtomicBool>,
}

impl Startup {
    fn new(duration: Duration, owner: VideoOwner) -> Self {
        Self {
            duration,
            cancelled: owner.abandoned,
        }
    }

    pub fn check(&self) -> CaptureResult<()> {
        if self.cancelled.load(Ordering::Acquire) {
            return Err(not_recording());
        }
        Ok(())
    }

    pub fn remaining(&self, granted_at: Instant) -> CaptureResult<Duration> {
        self.check()?;
        self.duration
            .checked_sub(granted_at.elapsed())
            .filter(|d| !d.is_zero())
            .ok_or_else(failed)
    }
}

struct Recording {
    sender: mpsc::Sender<Control>,
    thread: thread::JoinHandle<CaptureResult<CapturedVideo>>,
    deadline: Instant,
}

impl Recording {
    fn start(input: Input, settings: Settings, startup: &Startup) -> CaptureResult<Self> {
        let deadline = input.granted_at + startup.duration;
        let first = input.first_with(Some(startup))?;
        let size = (first.width, first.height);
        let mut encoder = Encoder::start(&settings, &first)?;
        let mut pixels = gst::Buffer::from_slice(first.pixels);
        let (sender, receiver) = mpsc::channel();
        // WebM timestamps start at zero even if negotiating the first frame
        // took time. The sharing deadline never moves with the media clock.
        startup.remaining(input.granted_at)?;
        let start = Instant::now();
        let fps = u64::from(settings.fps);
        let frame_limit = settings.duration.as_millis() as u64 * fps / 1000;
        encoder.push(&pixels, 0)?;
        startup.remaining(input.granted_at)?;
        let abandoned = startup.cancelled.clone();
        let thread = thread::Builder::new()
            .name("atrium-webm".into())
            .spawn(move || {
                // Compositors can send no new frames while a window is still.
                // Repeat only the last authorized frame on a monotonic clock.
                let mut index = 1;
                loop {
                    if abandoned.load(Ordering::Acquire) {
                        return Err(not_recording());
                    }
                    let next =
                        (start + Duration::from_nanos(index * 1_000_000_000 / fps)).min(deadline);
                    match receiver.recv_timeout(next.saturating_duration_since(Instant::now())) {
                        Ok(Control::Stop) => break,
                        Ok(Control::Discard) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                            return Err(not_recording())
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => (),
                    }
                    index = index.max(start.elapsed().as_nanos() as u64 * fps / 1_000_000_000);
                    if abandoned.load(Ordering::Acquire) {
                        return Err(not_recording());
                    }
                    if index >= frame_limit || Instant::now() >= deadline {
                        break;
                    }
                    match input.next(gst::ClockTime::ZERO, || {
                        if Instant::now() >= deadline {
                            Err(failed())
                        } else {
                            Ok(())
                        }
                    }) {
                        Ok(Some(frame)) if (frame.width, frame.height) == size => {
                            pixels = gst::Buffer::from_slice(frame.pixels);
                        }
                        Ok(None) => (),
                        // The user revoked access, the source ended or it resized.
                        // Finalize only the frames already received.
                        Ok(Some(_)) | Err(_) => break,
                    }
                    if Instant::now() >= deadline {
                        break;
                    }
                    encoder.push(&pixels, index)?;
                    index += 1;
                }
                drop(input);
                encoder.finish()
            })
            .map_err(|_| failed())?;
        Ok(Self {
            sender,
            thread,
            deadline,
        })
    }

    fn end(self, control: Control) -> CaptureResult<CapturedVideo> {
        let _ = self.sender.send(control);
        self.thread.join().unwrap_or_else(|_| Err(failed()))
    }
}

#[derive(Default)]
struct State {
    starting: Option<Arc<Startup>>,
    recording: Option<Recording>,
}

#[derive(Default)]
pub(in crate::capture) struct Recorder(Mutex<State>);

impl VideoBackend for Recorder {
    fn backend_name(&self) -> &str {
        "pipewire-webm"
    }

    fn capabilities(&self) -> VideoCapabilities {
        VideoCapabilities {
            available: plugins(VIDEO_PLUGINS)
                && sources().intersects(SourceType::MONITOR | SourceType::WINDOW),
            ..limits()
        }
    }

    fn start(&self, request: &VideoStartRequest) -> CaptureResult<()> {
        self.start_owned(request, VideoOwner::default())
    }

    fn start_owned(&self, request: &VideoStartRequest, owner: VideoOwner) -> CaptureResult<()> {
        if !request.consent {
            return Err(CaptureCommandError::new(
                "consent_required",
                "Recording requires explicit consent.",
            ));
        }
        let source = Source::parse(&request.source_id)?;
        let settings = Settings::new(request)?;
        if !plugins(VIDEO_PLUGINS) {
            return Err(unavailable());
        }
        self.start_with(settings.duration, owner, |startup| {
            Recording::start(Input::open(source, Some(startup))?, settings, startup)
        })
    }

    fn stop(&self) -> CaptureResult<CapturedVideo> {
        let recording = self
            .0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .recording
            .take()
            .ok_or_else(not_recording)?;
        recording
            .end(Control::Stop)
            .map_err(CaptureCommandError::after_recording)
    }

    fn cancel(&self) -> CaptureResult<()> {
        let mut state = self.0.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(startup) = &state.starting {
            startup.cancelled.store(true, Ordering::Release);
            return Err(
                CaptureCommandError::new("capture_busy", "Recording is still closing.")
                    .with_retryable(true),
            );
        }
        if let Some(recording) = state.recording.take() {
            let _ = recording.end(Control::Discard);
        }
        Ok(())
    }

    fn finished(&self) -> bool {
        self.0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .recording
            .as_ref()
            .is_some_and(|job| job.thread.is_finished() || Instant::now() >= job.deadline)
    }

    fn remaining(&self) -> Option<Duration> {
        self.0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .recording
            .as_ref()
            .map(|job| job.deadline.saturating_duration_since(Instant::now()))
    }
}

impl Recorder {
    fn start_with(
        &self,
        duration: Duration,
        owner: VideoOwner,
        open: impl FnOnce(&Startup) -> CaptureResult<Recording>,
    ) -> CaptureResult<()> {
        let mut slot = self.0.lock().unwrap_or_else(|p| p.into_inner());
        if slot.starting.is_some() || slot.recording.is_some() {
            return Err(CaptureCommandError::new(
                "video_already_recording",
                "A recording is active.",
            ));
        }
        let startup = Arc::new(Startup::new(duration, owner));
        startup.check()?;
        slot.starting = Some(startup.clone());
        drop(slot);
        // Clear this reservation even if a driver panics while configuring
        // the stream. The outer capture state still owns its restart veto.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| open(&startup)))
            .unwrap_or_else(|_| Err(failed()));
        let mut slot = self.0.lock().unwrap_or_else(|p| p.into_inner());
        slot.starting = None;
        let recording = result?;
        if startup.check().is_err() || Instant::now() >= recording.deadline {
            let _ = recording.end(Control::Discard);
            return Err(not_recording());
        }
        slot.recording = Some(recording);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_requires_the_webkit_playback_plugins_even_for_silent_clips() {
        for required in ["vp8dec", "matroskademux", "autoaudiosink"] {
            assert!(
                VIDEO_PLUGINS.contains(&required),
                "Missing {required} preflight"
            );
        }
    }

    fn test_recording(ms: u64) -> Recording {
        delayed_recording(ms, 0).unwrap()
    }

    fn delayed_recording(ms: u64, delay: u64) -> CaptureResult<Recording> {
        assert!(
            plugins(VIDEO_PLUGINS),
            "Install GStreamer base and good for Linux media tests"
        );
        let source = gst::ElementFactory::make("videotestsrc")
            .property("is-live", true)
            .build()
            .unwrap();
        let settings = Settings {
            width: 160,
            height: 100,
            fps: 10,
            duration: Duration::from_millis(ms),
        };
        source
            .static_pad("src")
            .unwrap()
            .add_probe(gst::PadProbeType::BUFFER, move |_, _| {
                thread::sleep(Duration::from_millis(delay));
                gst::PadProbeReturn::Remove
            });
        let startup = Startup::new(settings.duration, VideoOwner::default());
        Recording::start(Input::from_element(source).unwrap(), settings, &startup)
    }

    #[test]
    fn a_failed_portal_thread_does_not_reserve_all_future_recordings() {
        let backend = Recorder::default();
        let duration = Duration::from_secs(2);
        let failed = backend.start_with(duration, VideoOwner::default(), |_| {
            panic!("portal unavailable")
        });
        assert_eq!(failed.unwrap_err().code, "capture_failed");
        backend.cancel().unwrap();
        assert_eq!(
            backend
                .start_with(duration, VideoOwner::default(), |_| Err(not_recording()))
                .unwrap_err()
                .code,
            "video_not_recording"
        );
    }

    #[test]
    fn cancel_during_selection_rejects_late_start() {
        let backend = Recorder::default();
        let (entered, waiting) = mpsc::channel();
        let (release, selection) = mpsc::channel();
        thread::scope(|scope| {
            let recorder = &backend;
            let start = scope.spawn(move || {
                recorder.start_with(Duration::from_secs(2), VideoOwner::default(), |_| {
                    entered.send(()).unwrap();
                    let _ = selection.recv_timeout(Duration::from_secs(2));
                    delayed_recording(2000, 0)
                })
            });
            waiting.recv().unwrap();
            assert_eq!(backend.cancel().unwrap_err().code, "capture_busy");
            let _ = release.send(());
            assert!(start.join().unwrap().is_err());
            assert!(backend.remaining().is_none());
            assert_eq!(backend.stop().unwrap_err().code, "video_not_recording");
        });
    }

    #[test]
    fn owner_loss_interrupts_a_pending_picker_without_a_reply() {
        let backend = Recorder::default();
        let owner = VideoOwner::default();
        let lost = owner.abandoned.clone();
        let result = backend.start_with(Duration::from_secs(2), owner, |startup| {
            tauri::async_runtime::block_on(async {
                tokio::time::timeout(
                    Duration::from_secs(2),
                    super::super::portal::while_owned(Some(startup), async {
                        // CaptureState marks owner loss on the window thread;
                        // no separate cancel command can be sent by this page.
                        lost.store(true, Ordering::Release);
                        std::future::pending().await
                    }),
                )
                .await
                .expect("picker was left waiting for a reply")
            })
        });
        assert_eq!(result.unwrap_err().code, "video_not_recording");
        assert!(backend.0.lock().unwrap().starting.is_none());
    }

    #[test]
    fn cancellation_releases_a_live_input_without_a_first_frame() {
        gst::init().unwrap();
        let source = gst::ElementFactory::make("videotestsrc")
            .property("is-live", true)
            .build()
            .unwrap();
        let (entered, waiting) = mpsc::channel();
        source
            .static_pad("src")
            .unwrap()
            .add_probe(gst::PadProbeType::BUFFER, move |_, _| {
                let _ = entered.send(());
                gst::PadProbeReturn::Drop
            });
        let backend = Recorder::default();
        thread::scope(|scope| {
            let start = scope.spawn(|| {
                backend.start_with(Duration::from_secs(20), VideoOwner::default(), |startup| {
                    let input = Input::from_element(source.clone())?;
                    let _ = input.first_with(Some(startup))?;
                    panic!("unexpected frame")
                })
            });
            waiting.recv_timeout(Duration::from_secs(3)).unwrap();
            assert_eq!(backend.cancel().unwrap_err().code, "capture_busy");
            assert_eq!(
                start.join().unwrap().unwrap_err().code,
                "video_not_recording"
            );
        });
        assert_eq!(source.current_state(), gst::State::Null);
        assert!(backend.remaining().is_none());
    }

    #[test]
    fn first_frame_after_deadline_never_starts_a_recording() {
        assert!(delayed_recording(100, 250).is_err());
    }

    #[test]
    fn remaining_charges_first_frame_wait() {
        let backend = Recorder::default();
        backend.0.lock().unwrap().recording = Some(delayed_recording(2000, 250).unwrap());
        let remaining = backend.remaining().unwrap();
        backend.cancel().unwrap();
        assert!(remaining <= Duration::from_millis(1800), "{remaining:?}");
    }

    #[test]
    fn real_encoder_stops_without_a_webview_and_returns_a_decodable_clip() {
        let recording = test_recording(600);
        let end = recording.deadline + Duration::from_secs(5);
        while !recording.thread.is_finished() && Instant::now() < end {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(recording.thread.is_finished());
        let video = recording.end(Control::Stop).unwrap();
        assert_eq!((video.width, video.height), (132, 100));
        assert_eq!(video.fps, 10.0);
        assert!((1..=6).contains(&video.frame_count.unwrap()));
        assert!((100..=600).contains(&video.duration_ms));
        let pipeline = Pipeline(gst::parse::launch("appsrc name=data ! matroskademux ! vp8dec ! videoconvert ! video/x-raw,format=BGRx ! appsink name=frames sync=false")
            .unwrap().downcast::<gst::Pipeline>().unwrap());
        let data = pipeline
            .0
            .by_name("data")
            .unwrap()
            .downcast::<gst_app::AppSrc>()
            .unwrap();
        let frames = pipeline
            .0
            .by_name("frames")
            .unwrap()
            .downcast::<gst_app::AppSink>()
            .unwrap();
        pipeline.0.set_state(gst::State::Playing).unwrap();
        data.push_buffer(gst::Buffer::from_slice(video.bytes))
            .unwrap();
        data.end_of_stream().unwrap();
        let mut count = 0;
        while let Some(sample) = frames.try_pull_sample(gst::ClockTime::from_seconds(3)) {
            let info = gst_video::VideoInfo::from_caps(sample.caps().unwrap()).unwrap();
            assert_eq!((info.width(), info.height()), (video.width, video.height));
            count += 1;
        }
        assert!(frames.is_eos());
        assert_eq!(Some(count), video.frame_count);
    }

    #[test]
    fn manual_stop_collects_once_and_cancel_discards_every_frame() {
        let backend = Recorder::default();
        backend.0.lock().unwrap().recording = Some(test_recording(120_000));
        assert!(!backend.finished());
        let first = backend.stop().unwrap();
        assert!(first.duration_ms < 120_000);
        assert_eq!(backend.stop().unwrap_err().code, "video_not_recording");
        backend.0.lock().unwrap().recording = Some(test_recording(120_000));
        backend.cancel().unwrap();
        assert_eq!(backend.stop().unwrap_err().code, "video_not_recording");
        backend.cancel().unwrap();
    }

    #[test]
    fn invalid_or_subframe_settings_are_refused_before_any_portal_interaction() {
        let request = VideoStartRequest {
            source_id: "portal:screen".into(),
            consent: true,
            max_duration_ms: None,
            width: None,
            height: None,
            fps: None,
        };
        for invalid in [
            VideoStartRequest {
                width: Some(1),
                ..request.clone()
            },
            VideoStartRequest {
                height: Some(1081),
                ..request.clone()
            },
            VideoStartRequest {
                fps: Some(0),
                ..request.clone()
            },
            VideoStartRequest {
                fps: Some(31),
                ..request.clone()
            },
            VideoStartRequest {
                max_duration_ms: Some(120_001),
                ..request.clone()
            },
            VideoStartRequest {
                max_duration_ms: Some(20),
                ..request.clone()
            },
        ] {
            assert_eq!(
                Recorder::default().start(&invalid).unwrap_err().code,
                "video_limit_exceeded"
            );
        }
    }
}
