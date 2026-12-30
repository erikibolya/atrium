//! A single WGC producer and a single synchronous encoder. Keep one waiting
//! frame at most, and release the source before waiting for the MP4 trailer.

use crate::{pixels, session::Control, Clip, Error, Settings, MAX_BYTES};
use std::{
    sync::mpsc::{self, Receiver, SyncSender, TrySendError},
    task::Poll,
    thread,
    time::{Duration, Instant},
};

const TICKS: u64 = 10_000_000; // Media Foundation uses 100 ns units.
const POLL: Duration = Duration::from_millis(12);
const FIRST_FRAME: Duration = Duration::from_secs(4);
const PREPARE: Duration = Duration::from_secs(4);
const RETRY: Duration = Duration::from_millis(3);
const START_ENCODER: Duration = Duration::from_secs(8);

trait Source {
    // Only an observed Closed event or size change authorizes a partial clip.
    fn ended_at(&self) -> Option<Instant>;
    // Drain metadata/surfaces without copying pixels between sample times.
    fn refresh(&mut self) -> Result<(), Error> {
        Ok(())
    }
    // Pending is a submitted GPU copy; Ready(None) means a static source.
    fn next(&mut self) -> Result<Poll<Option<Vec<u8>>>, Error>;
}

trait Writer {
    fn write(&mut self, nv12: &[u8], start: i64, duration: i64) -> Result<(), Error>;
    fn finish(self) -> Result<Vec<u8>, Error>;
}

#[cfg(windows)]
mod windows_capture;
#[cfg(windows)]
pub(super) use windows_capture::capture;

#[derive(Clone, Copy)]
struct Format {
    source: (u32, u32),
    output: (u32, u32),
    fps: u32,
    duration: Duration,
}

impl Format {
    fn new(source: (u32, u32), settings: Settings) -> Result<Self, Error> {
        Ok(Self {
            source,
            output: pixels::output_size(source, settings.size)?,
            fps: settings.fps,
            duration: Duration::from_millis(settings.duration_ms),
        })
    }

    fn limit(self) -> u64 {
        // A final sample may cover a partial frame interval.
        (self.duration.as_millis() as u64 * u64::from(self.fps)).div_ceil(1000)
    }

    fn due(self, index: u64) -> Duration {
        Duration::from_nanos((index * 1_000_000_000).div_ceil(u64::from(self.fps)))
    }

    fn index(self, elapsed: Duration) -> u64 {
        (elapsed.min(self.duration).as_nanos() * u128::from(self.fps) / 1_000_000_000) as u64
    }

    fn pts(self, index: u64) -> i64 {
        (index * TICKS / u64::from(self.fps)) as i64
    }
}

enum Sample {
    // None repeats the last authorized frame: a static window can stop
    // delivering updates. Dropped samples do not accelerate the recording.
    Frame(u64, Option<Vec<u8>>),
    End(Duration),
}

fn encode(
    control: &Control,
    format: Format,
    mut writer: impl Writer,
    frames: Receiver<Sample>,
) -> Result<Clip, Error> {
    let mut previous: Option<Vec<u8>> = None;
    let mut last = 0;
    let mut count = 0;
    while let Ok(sample) = frames.recv() {
        control.check()?;
        match sample {
            Sample::Frame(index, next) => {
                if index >= format.limit()
                    || (count > 0 && index <= last)
                    || (count == 0 && index != 0)
                {
                    return Err(Error::Failed);
                }
                if let Some(frame) = &previous {
                    let start = format.pts(last);
                    writer.write(frame, start, format.pts(index) - start)?;
                }
                if let Some(bgra) = next {
                    previous = Some(pixels::nv12(&bgra, format.source, format.output)?);
                } else if previous.is_none() {
                    return Err(Error::Failed);
                }
                last = index;
                count += 1;
            }
            Sample::End(elapsed) => {
                let frame = previous.ok_or(Error::Failed)?;
                let start = format.pts(last);
                let end = (((elapsed.min(format.duration).as_nanos() + 50) / 100) as i64)
                    .max(start + 1)
                    .min((format.duration.as_nanos() / 100) as i64);
                writer.write(&frame, start, end - start)?;
                control.check()?;
                let bytes = writer.finish()?;
                control.check()?;
                if bytes.len() > MAX_BYTES {
                    return Err(Error::TooLarge);
                }
                if bytes.len() < 12 || bytes.get(4..8) != Some(b"ftyp") {
                    return Err(Error::Failed);
                }
                return Ok(Clip {
                    bytes,
                    width: format.output.0,
                    height: format.output.1,
                    duration_ms: (end as u64).div_ceil(10_000),
                    fps: format.fps,
                    frame_count: count,
                });
            }
        }
    }
    // Disconnect without a clean End is always a discard.
    Err(Error::Cancelled)
}

struct Produced {
    elapsed: Duration,
    tail: Option<Sample>,
}

fn produce<S: Source>(
    control: &Control,
    format: Format,
    open: impl FnOnce(&mut dyn FnMut() -> Result<(), Error>) -> Result<S, Error>,
    output: &SyncSender<Sample>,
) -> Result<Produced, Error> {
    control.check()?;
    let prepare_until = Instant::now() + PREPARE;
    let mut authorized = None;
    let mut source = open(&mut || {
        control.check()?;
        if control.stop.get().is_some() || authorized.is_some() {
            return Err(Error::Cancelled);
        }
        let now = Instant::now();
        if now >= prepare_until {
            return Err(Error::Timeout);
        }
        authorized = Some(now);
        Ok(())
    })?;
    let share = authorized.ok_or(Error::Cancelled)?;
    let deadline = share + format.duration;
    let first_until = deadline.min(share + FIRST_FRAME);
    let first = loop {
        control.check()?;
        if source.ended_at().is_some() {
            return Err(Error::SourceLost);
        }
        if Instant::now() >= first_until {
            return Err(Error::Timeout);
        }
        if let Poll::Ready(Some(bytes)) = source.next()? {
            break bytes;
        }
        thread::park_timeout(RETRY.min(first_until.saturating_duration_since(Instant::now())));
    };
    control.check()?;
    let start = Instant::now();
    if start >= first_until {
        return Err(Error::Timeout);
    }
    if source.ended_at().is_some() {
        return Err(Error::SourceLost);
    }
    output
        .try_send(Sample::Frame(0, Some(first)))
        .map_err(|_| Error::Failed)?;
    control.started(deadline)?;
    let mut next = 1;
    let mut tail = None;
    // Keep draining WGC even during a slow Map or a full encoder channel.
    // Never queue more CPU copies while the current one is outstanding.
    let mut refresh_at = start;
    let mut pending = None;
    loop {
        control.check()?;
        let now = Instant::now();
        if control.stop.get().is_some() || now >= deadline || source.ended_at().is_some() {
            break;
        }
        let due = (start + format.due(next)).min(deadline);
        if due < deadline && now >= refresh_at && (now < due || pending.is_some() || tail.is_some())
        {
            match source.refresh() {
                Ok(()) => refresh_at = Instant::now() + POLL,
                Err(Error::SourceLost) if source.ended_at().is_some() => break,
                Err(error) => return Err(error),
            }
            continue;
        }
        if let Some(sample) = tail.take() {
            match output.try_send(sample) {
                Ok(()) => (),
                Err(TrySendError::Full(unsent)) => {
                    tail = Some(unsent);
                    thread::park_timeout(RETRY.min(deadline - now));
                }
                Err(TrySendError::Disconnected(_)) => return Err(Error::Failed),
            }
            continue;
        }
        if now < due {
            thread::park_timeout((due - now).min(POLL));
            continue;
        }
        // A delayed readback belongs to its submission tick. Skip missed
        // ticks only once the accepted sample has reached the encoder.
        let index = pending.unwrap_or_else(|| next.max(format.index(now - start)));
        if index >= format.limit() {
            break;
        }
        let data = match source.next() {
            Ok(Poll::Ready(data)) => data,
            Ok(Poll::Pending) => {
                pending = Some(index);
                thread::park_timeout(RETRY.min(deadline.saturating_duration_since(Instant::now())));
                continue;
            }
            Err(Error::SourceLost) if source.ended_at().is_some() => break,
            Err(error) => return Err(error),
        };
        // Do not discard the only update of a now-static window. Retry this
        // frame while the codec is busy, skipping missed ticks on resumption.
        control.check()?;
        if control.stop.get().is_some() || Instant::now() >= deadline || source.ended_at().is_some()
        {
            break;
        }
        tail = Some(Sample::Frame(index, data));
        pending = None;
        next = index + 1;
    }
    // Freeze the timeline before dropping the session: native Close may block.
    let mut end = Instant::now().min(deadline);
    if let Some(stop) = control.stop.get() {
        end = end.min(*stop);
    }
    if let Some(lost) = source.ended_at() {
        end = end.min(lost);
    }
    Ok(Produced {
        elapsed: end.saturating_duration_since(start),
        tail,
    })
}

fn run<S: Source, W: Writer>(
    control: &Control,
    format: Format,
    open: impl FnOnce(&mut dyn FnMut() -> Result<(), Error>) -> Result<S, Error>,
    writer: impl FnOnce() -> Result<W, Error> + Send,
) -> Result<Clip, Error> {
    thread::scope(|scope| {
        let (output, frames) = mpsc::sync_channel(1);
        let (ready, wait) = mpsc::sync_channel(1);
        let codec = thread::Builder::new()
            .name("atrium-mp4".into())
            .spawn_scoped(scope, move || {
                control.check()?;
                let encoder = writer()?;
                ready.send(()).map_err(|_| Error::Cancelled)?;
                encode(control, format, encoder, frames)
            })
            .map_err(|_| Error::Failed)?;
        // Never start sharing while waiting for an encoder. Drop the sender
        // even on startup failure, letting the consumer exit without a trailer.
        let produced = (|| {
            wait.recv_timeout(START_ENCODER)
                .map_err(|error| match error {
                    mpsc::RecvTimeoutError::Disconnected => Error::Failed,
                    mpsc::RecvTimeoutError::Timeout => Error::Timeout,
                })?;
            let end = produce(control, format, open, &output)?;
            // `produce` owns and has already dropped the entire WGC session.
            control.check()?;
            if let Some(sample) = end.tail {
                output.send(sample).map_err(|_| Error::Failed)?;
                control.check()?;
            }
            output
                .send(Sample::End(end.elapsed))
                .map_err(|_| Error::Failed)
        })();
        drop(output);
        let encoded = codec.join().map_err(|_| Error::Failed)?;
        match (produced, encoded) {
            (Err(error), Err(Error::Cancelled) | Ok(_)) => Err(error),
            (_, result) => result,
        }
    })
}

#[cfg(test)]
mod tests;
