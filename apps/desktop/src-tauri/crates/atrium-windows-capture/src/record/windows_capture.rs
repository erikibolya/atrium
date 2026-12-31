use super::{run, Control, Format, Poll, Source, Writer};
use crate::{encoder::Encoder, frames::Frames, picker::Apartment, Clip, Error, Settings};
use windows::Graphics::Capture::GraphicsCaptureItem;

impl Source for Frames {
    fn ended_at(&self) -> Option<std::time::Instant> {
        Frames::ended_at(self)
    }

    fn refresh(&mut self) -> Result<(), Error> {
        Frames::refresh(self)
    }

    fn next(&mut self) -> Result<Poll<Option<Vec<u8>>>, Error> {
        self.try_frame()
    }
}

// Field order guarantees MFShutdown before RoUninitialize on cancellation.
struct Sink {
    encoder: Encoder,
    _mta: Apartment,
}

impl Writer for Sink {
    fn write(&mut self, nv12: &[u8], start: i64, duration: i64) -> Result<(), Error> {
        self.encoder.write(nv12, start, duration)
    }

    fn finish(self) -> Result<Vec<u8>, Error> {
        self.encoder.finish()
    }
}

pub(crate) fn capture(
    control: &Control,
    settings: Settings,
    item: GraphicsCaptureItem,
) -> Result<Clip, Error> {
    let size = item.Size().map_err(|_| Error::Failed)?;
    if size.Width <= 0 || size.Height <= 0 {
        return Err(Error::SourceLost);
    }
    let format = Format::new((size.Width as u32, size.Height as u32), settings)?;
    run(
        control,
        format,
        move |authorize| Frames::start(item, format.source, authorize),
        move || {
            let mta = Apartment::worker()?;
            Ok(Sink {
                encoder: Encoder::new(format.output, format.fps)?,
                _mta: mta,
            })
        },
    )
}
