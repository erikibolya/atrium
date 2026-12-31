//! Copy only negotiated system-memory pixels. Portal sizes describe logical
//! compositor coordinates and can differ from the actual buffer on HiDPI.

use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gst::prelude::*;
use gst_video::prelude::*;

use super::{
    failed, image, portal::Grant, sources, unavailable, video::Startup, CaptureCommandError,
    CaptureResult, Pipeline, Source,
};

static IN_USE: AtomicBool = AtomicBool::new(false);

struct Reservation;

impl Drop for Reservation {
    fn drop(&mut self) {
        IN_USE.store(false, Ordering::Release);
    }
}

pub(super) struct Input {
    pub granted_at: Instant,
    pipeline: Pipeline,
    sink: gst_app::AppSink,
    grant: Option<Grant>,
    _reservation: Option<Reservation>,
}

pub(super) struct Frame {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Frame {
    fn copy(sample: gst::Sample) -> CaptureResult<Self> {
        let info = gst_video::VideoInfo::from_caps(sample.caps().ok_or_else(failed)?)
            .map_err(|_| failed())?;
        let (width, height) = (info.width(), info.height());
        image::validate_dimensions(width, height)?;
        if info.format() != gst_video::VideoFormat::Bgrx {
            return Err(failed());
        }
        let frame = gst_video::VideoFrameRef::from_buffer_ref_readable(
            sample.buffer().ok_or_else(failed)?,
            &info,
        )
        .map_err(|_| failed())?;
        let stride = usize::try_from(frame.plane_stride()[0]).map_err(|_| failed())?;
        let row = width as usize * 4;
        if stride < row {
            return Err(failed());
        }
        let data = frame.plane_data(0).map_err(|_| failed())?;
        let mut pixels = Vec::with_capacity(row * height as usize);
        for line in data.chunks(stride).take(height as usize) {
            pixels.extend_from_slice(line.get(..row).ok_or_else(failed)?);
        }
        if pixels.len() != row * height as usize {
            return Err(failed());
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }
}

impl Input {
    pub fn open(source: Source, video: Option<&Startup>) -> CaptureResult<Self> {
        if IN_USE.swap(true, Ordering::AcqRel) {
            return Err(CaptureCommandError::new(
                "capture_busy",
                "Another capture is in progress.",
            ));
        }
        let reservation = Reservation;
        if !sources().contains(source.kind()) {
            return Err(unavailable());
        }
        let grant = Grant::request(source, video)?;
        if let Some(video) = video {
            video.remaining(grant.granted_at)?;
        }
        let element = gst::ElementFactory::make("pipewiresrc")
            .property("fd", grant.fd.as_raw_fd())
            .build()
            .map_err(|_| unavailable())?;
        // Prefer stable object serials on recent desktops; a node ID is
        // valid only in the lifetime of this explicitly granted remote.
        if let Some(serial) = grant
            .serial
            .filter(|_| element.has_property("target-object"))
        {
            element.set_property("target-object", serial.to_string());
        } else {
            element.set_property("path", grant.node.to_string());
        }
        if element.has_property("on-disconnect") {
            element.set_property_from_str("on-disconnect", "eos");
        }
        if let Some(video) = video {
            video.remaining(grant.granted_at)?;
        }
        let mut input = Self::from_element(element)?;
        input.granted_at = grant.granted_at;
        input.grant = Some(grant);
        input._reservation = Some(reservation);
        Ok(input)
    }

    pub(super) fn from_element(source: gst::Element) -> CaptureResult<Self> {
        let granted_at = Instant::now();
        let sink = gst_app::AppSink::builder()
            .caps(
                &gst::Caps::builder("video/x-raw")
                    .field("format", "BGRx")
                    .build(),
            )
            .sync(false)
            .max_buffers(1)
            .drop(true)
            .wait_on_eos(false)
            .enable_last_sample(false)
            .build();
        let convert = gst::ElementFactory::make("videoconvert")
            .build()
            .map_err(|_| unavailable())?;
        let pipeline = Pipeline::play(&[&source, &convert, sink.upcast_ref()])?;
        Ok(Self {
            granted_at,
            pipeline,
            sink,
            grant: None,
            _reservation: None,
        })
    }

    pub fn first(&self) -> CaptureResult<Frame> {
        self.first_with(None)
    }

    pub fn first_with(&self, video: Option<&Startup>) -> CaptureResult<Frame> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(8) {
            let mut wait = Duration::from_millis(50);
            if let Some(video) = video {
                wait = wait.min(video.remaining(self.granted_at)?);
            }
            if let Some(frame) = self.next(
                gst::ClockTime::from_nseconds(wait.as_nanos() as u64),
                || {
                    if let Some(video) = video {
                        video.remaining(self.granted_at)?;
                    }
                    Ok(())
                },
            )? {
                return Ok(frame);
            }
        }
        Err(failed())
    }

    pub fn next(
        &self,
        wait: gst::ClockTime,
        check: impl Fn() -> CaptureResult<()>,
    ) -> CaptureResult<Option<Frame>> {
        self.read_frame(
            || self.grant.as_ref().is_some_and(Grant::closed),
            || self.sink.try_pull_sample(wait),
            Frame::copy,
            check,
        )
    }

    fn read_frame(
        &self,
        closed: impl Fn() -> bool,
        pull: impl FnOnce() -> Option<gst::Sample>,
        copy: impl FnOnce(gst::Sample) -> CaptureResult<Frame>,
        check: impl Fn() -> CaptureResult<()>,
    ) -> CaptureResult<Option<Frame>> {
        let require_grant = || if closed() { Err(failed()) } else { Ok(()) };
        require_grant()?;
        if self.pipeline.error() {
            return Err(failed());
        }
        // Even an empty pull must observe revocation: Ok(None) lets the
        // recorder repeat the previous frame. Screenshots have no video clock.
        let sample = pull();
        require_grant()?;
        let Some(sample) = sample else {
            return if self.sink.is_eos() {
                Err(failed())
            } else {
                Ok(None)
            };
        };
        check()?;
        let frame = copy(sample)?;
        check()?;
        require_grant()?;
        Ok(Some(frame))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn synthetic_input() -> Input {
        gst::init().unwrap();
        let source = gst::ElementFactory::make("videotestsrc")
            .property("num-buffers", 1i32)
            .build()
            .unwrap();
        Input::from_element(source).unwrap()
    }

    #[test]
    fn grant_lost_during_pull_rejects_sample_before_copy() {
        revoke_during_read(true);
    }

    #[test]
    fn grant_lost_during_copy_rejects_pixels_before_return() {
        revoke_during_read(false);
    }

    #[test]
    fn closed_empty_pull_cannot_repeat_previous_frame() {
        gst::init().unwrap();
        let input =
            Input::from_element(gst_app::AppSrc::builder().is_live(true).build().upcast()).unwrap();
        let closed = Cell::new(false);
        let result = input.read_frame(
            || closed.get(),
            || {
                let sample = input.sink.try_pull_sample(gst::ClockTime::ZERO);
                assert!(sample.is_none() && !input.sink.is_eos());
                closed.set(true);
                sample
            },
            Frame::copy,
            || Ok(()),
        );
        assert!(closed.get());
        assert!(matches!(result, Err(error) if error.code == "capture_failed"));
    }

    fn revoke_during_read(during_pull: bool) {
        let input = synthetic_input();
        let closed = AtomicBool::new(false);
        let copied = Cell::new(false);
        let result = input.read_frame(
            || closed.load(Ordering::Acquire),
            || {
                let sample = input
                    .sink
                    .try_pull_sample(gst::ClockTime::from_seconds(3))
                    .unwrap();
                if during_pull {
                    closed.store(true, Ordering::Release);
                }
                Some(sample)
            },
            |sample| {
                let frame = Frame::copy(sample).unwrap();
                copied.set(true);
                closed.store(true, Ordering::Release);
                Ok(frame)
            },
            || Ok(()),
        );
        assert!(closed.load(Ordering::Acquire));
        assert!(matches!(result, Err(error) if error.code == "capture_failed"));
        assert_eq!(copied.get(), !during_pull);
    }

    #[test]
    fn deadline_is_checked_independently_before_and_after_copy() {
        for expire_at in [1, 2] {
            let input = synthetic_input();
            let checks = Cell::new(0);
            let result = input.next(gst::ClockTime::from_seconds(3), || {
                checks.set(checks.get() + 1);
                if checks.get() == expire_at {
                    return Err(CaptureCommandError::new("expired", "Deadline reached."));
                }
                Ok(())
            });
            assert!(matches!(result, Err(error) if error.code == "expired"));
            assert_eq!(checks.get(), expire_at);
        }
    }

    #[test]
    fn copy_uses_negotiated_stride_and_never_exposes_padding() {
        gst::init().unwrap();
        let caps = gst::Caps::builder("video/x-raw")
            .field("format", "BGRx")
            .field("width", 2i32)
            .field("height", 2i32)
            .build();
        let mut buffer = gst::Buffer::from_slice(
            [
                [1, 2, 3, 0].repeat(2),
                vec![77; 8],
                [4, 5, 6, 0].repeat(2),
                vec![99; 8],
            ]
            .concat(),
        );
        gst_video::VideoMeta::add_full(
            buffer.make_mut(),
            gst_video::VideoFrameFlags::empty(),
            gst_video::VideoFormat::Bgrx,
            2,
            2,
            &[0],
            &[16],
        )
        .unwrap();
        let frame =
            Frame::copy(gst::Sample::builder().caps(&caps).buffer(&buffer).build()).unwrap();
        assert_eq!((frame.width, frame.height), (2, 2));
        assert_eq!(
            frame.pixels,
            [[1, 2, 3, 0].repeat(2), [4, 5, 6, 0].repeat(2)].concat()
        );
    }
}
