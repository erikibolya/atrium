//! Copy only negotiated system-memory pixels. Portal sizes describe logical
//! compositor coordinates and can differ from the actual buffer on HiDPI.

use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gst::prelude::*;
use gst_video::prelude::*;

use super::{
    failed, image, portal::Grant, sources, unavailable, CaptureCommandError, CaptureResult,
    Pipeline, Source,
};

static IN_USE: AtomicBool = AtomicBool::new(false);

struct Reservation;

impl Drop for Reservation {
    fn drop(&mut self) {
        IN_USE.store(false, Ordering::Release);
    }
}

pub(super) struct Input {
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
    pub fn open(source: Source, video: bool) -> CaptureResult<Self> {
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
        let mut input = Self::from_element(element)?;
        input.grant = Some(grant);
        input._reservation = Some(reservation);
        Ok(input)
    }

    pub(super) fn from_element(source: gst::Element) -> CaptureResult<Self> {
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
            pipeline,
            sink,
            grant: None,
            _reservation: None,
        })
    }

    pub fn first(&self) -> CaptureResult<Frame> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(8) {
            if let Some(frame) = self.next(gst::ClockTime::from_mseconds(50))? {
                return Ok(frame);
            }
        }
        Err(failed())
    }

    pub fn next(&self, wait: gst::ClockTime) -> CaptureResult<Option<Frame>> {
        if self.grant.as_ref().is_some_and(Grant::closed) || self.pipeline.error() {
            return Err(failed());
        }
        match self.sink.try_pull_sample(wait) {
            Some(sample) => Ok(Some(Frame::copy(sample)?)),
            None if self.sink.is_eos() => Err(failed()),
            None => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
