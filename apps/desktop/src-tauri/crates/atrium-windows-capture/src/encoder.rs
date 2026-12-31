//! Video-only sink writer. Caller owns the MTA apartment for
//! the entire operation, including the capability probe and cancellation.
#![cfg(windows)]

// Keep native failures visible in the synthetic test before the public API
// reduces them to a capability flag. Never log frame or stream contents.
macro_rules! mf {
    ($operation:expr, $call:expr) => {{
        let result = $call;
        #[cfg(test)]
        if let Err(error) = &result {
            eprintln!("{}: {error:?}", $operation);
        }
        result
    }};
}

mod completion;
mod runtime;
#[cfg(test)]
mod tests;

use crate::{stream, Error, MAX_DURATION_MS, MAX_FPS, MAX_HEIGHT, MAX_WIDTH};
use completion::Completion;
use runtime::Runtime;
use windows::{core::Result as WinResult, Win32::Media::MediaFoundation::*};

const END_100NS: i64 = MAX_DURATION_MS as i64 * 10_000;

pub struct Encoder {
    // Field order matters on cancellation too: release COM before MFShutdown.
    writer: IMFSinkWriter,
    completion: Completion,
    output: Option<stream::Output>,
    runtime: Runtime,
    index: u32,
    frame_bytes: usize,
    remaining: u64,
    end: i64,
}

impl Encoder {
    pub fn supported() -> bool {
        let Ok(mut encoder) = mf!("probe setup", Self::new((320, 240), 30)) else {
            return false;
        };
        let mut black = vec![128; 320 * 240 * 3 / 2];
        black[..320 * 240].fill(16);
        if mf!("probe write", encoder.write(&black, 0, 333_333)).is_err() {
            return false;
        }
        let Ok(mp4) = mf!("probe finish", encoder.finish()) else {
            return false;
        };
        let valid = mp4.get(4..8) == Some(b"ftyp");
        #[cfg(test)]
        if !valid {
            eprintln!("probe: missing leading ftyp ({} bytes)", mp4.len());
        }
        valid
    }

    pub fn new(size: (u32, u32), fps: u32) -> Result<Self, Error> {
        let (w, h) = size;
        if !(2..=MAX_WIDTH).contains(&w)
            || !(2..=MAX_HEIGHT).contains(&h)
            || (w | h) & 1 != 0
            || !(1..=MAX_FPS).contains(&fps)
        {
            return Err(Error::InvalidSettings);
        }
        let runtime = mf!("MF startup", Runtime::start()).map_err(|_| Error::Unavailable)?;
        let (stream, output) = stream::new();
        let (callback, completion) = Completion::channel();
        let writer = mf!("sink writer", runtime.writer(&stream, &callback))
            .map_err(|_| Error::Unavailable)?;
        let index = mf!("media types", configure(&runtime, &writer, w, h, fps))
            .map_err(|_| Error::Unavailable)?;
        Ok(Self {
            writer,
            completion,
            output: Some(output),
            runtime,
            index,
            frame_bytes: (w * h * 3 / 2) as usize,
            remaining: MAX_DURATION_MS * u64::from(fps) / 1000,
            end: 0,
        })
    }

    pub fn write(
        &mut self,
        nv12: &[u8],
        start_100ns: i64,
        duration_100ns: i64,
    ) -> Result<(), Error> {
        if self.output.is_none() {
            return Err(Error::Failed);
        }
        let end = start_100ns
            .checked_add(duration_100ns)
            .ok_or(Error::InvalidSettings)?;
        if nv12.len() != self.frame_bytes
            || start_100ns < self.end
            || duration_100ns <= 0
            || end > END_100NS
            || self.remaining == 0
        {
            return Err(Error::InvalidSettings);
        }
        if mf!("submit", self.submit(nv12, start_100ns, duration_100ns)).is_err() {
            // A native write failure permanently invalidates the recording.
            return Err(failure(self.output.take()));
        }
        self.end = end;
        self.remaining -= 1;
        Ok(())
    }

    fn submit(&self, nv12: &[u8], start: i64, duration: i64) -> WinResult<()> {
        // Bounded by MAX_WIDTH * MAX_HEIGHT * 3/2. The writer may retain
        // samples asynchronously, so every submission owns fresh storage.
        let len = nv12.len() as u32;
        let buffer = self.runtime.buffer(len)?;
        let sample = self.runtime.sample()?;
        // SAFETY: successful Lock on this new MF memory buffer guarantees
        // len writable bytes disjoint from nv12. No exit or panic point
        // between Lock and Unlock. COM references live through WriteSample.
        unsafe {
            let mut dst = std::ptr::null_mut();
            buffer.Lock(&mut dst, None, None)?;
            std::ptr::copy_nonoverlapping(nv12.as_ptr(), dst, nv12.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(len)?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(start)?;
            sample.SetSampleDuration(duration)?;
            self.writer.WriteSample(self.index, &sample)
        }
    }

    pub fn finish(self) -> Result<Vec<u8>, Error> {
        if self.end == 0 || self.output.is_none() {
            return Err(Error::Failed);
        }
        let result = self.completion.finish(&self.writer, self.index);
        #[cfg(test)]
        if result.is_err() {
            let mut stats = MF_SINK_WRITER_STATISTICS {
                cb: std::mem::size_of::<MF_SINK_WRITER_STATISTICS>() as u32,
                ..Default::default()
            };
            // SAFETY: the live writer owns this stream; cb describes the output buffer.
            if unsafe { self.writer.GetStatistics(self.index, &mut stats) }.is_ok() {
                eprintln!(
                    "MF samples: received {}, encoded {}, processed {}",
                    stats.qwNumSamplesReceived,
                    stats.qwNumSamplesEncoded,
                    stats.qwNumSamplesProcessed
                );
            }
        }
        drop(self.writer);
        if result.is_err() {
            return Err(failure(self.output));
        }
        self.output.ok_or(Error::Failed)?.finish()
    }
}

fn failure(output: Option<stream::Output>) -> Error {
    // Preserve the stream's sticky cap error even when MF wraps the HRESULT.
    output
        .and_then(|out| out.finish().err())
        .unwrap_or(Error::Failed)
}

fn configure(
    runtime: &Runtime,
    writer: &IMFSinkWriter,
    w: u32,
    h: u32,
    fps: u32,
) -> WinResult<u32> {
    let output = runtime.media_type()?;
    let input = runtime.media_type()?;
    let pair = |high: u32, low: u32| (u64::from(high) << 32) | u64::from(low);
    // SAFETY: live MF interfaces, GUID references valid for each call and
    // the stream index is obtained from this writer's only AddStream.
    unsafe {
        for (ty, subtype) in [(&output, MFVideoFormat_H264), (&input, MFVideoFormat_NV12)] {
            ty.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            ty.SetGUID(&MF_MT_SUBTYPE, &subtype)?;
            ty.SetUINT64(&MF_MT_FRAME_SIZE, pair(w, h))?;
            ty.SetUINT64(&MF_MT_FRAME_RATE, pair(fps, 1))?;
            ty.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
            ty.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            ty.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
            ty.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
            ty.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
            ty.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
        }
        output.SetUINT32(&MF_MT_AVG_BITRATE, 3_000_000)?;
        // Positive stride: compact top-down Y followed by interleaved UV.
        input.SetUINT32(&MF_MT_DEFAULT_STRIDE, w)?;
        input.SetUINT32(&MF_MT_FIXED_SIZE_SAMPLES, 1)?;
        input.SetUINT32(&MF_MT_SAMPLE_SIZE, w * h * 3 / 2)?;
        let index = mf!("AddStream H.264", writer.AddStream(&output))?;
        mf!(
            "SetInputMediaType NV12",
            writer.SetInputMediaType(index, &input, None)
        )?;
        mf!("BeginWriting", writer.BeginWriting())?;
        Ok(index)
    }
}
