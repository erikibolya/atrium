//! Conservative container metadata, independent of optional preview decoding.
//! Only descend fixed paths. Skip payloads (including mdat) by checked length.
//! Missing, ambiguous and unsupported headers supply no new constraints.

use std::io::{Cursor, Read, Seek, SeekFrom};

use crate::error::ApiError;
use atrium_contracts::capture::{Annotation, AnnotationTime};

use super::{ApiResult, DetectedMedia, VisualConfig, validation_issue};

mod mp4;
#[cfg(test)]
mod tests;
mod webm;

struct Header {
    dimensions: Option<(u32, u32)>,
    duration_ms: Option<u64>,
}

pub(in crate::visual) fn validate(
    detected: &DetectedMedia,
    bytes: &[u8],
    annotations: &[Annotation],
    config: &VisualConfig,
) -> ApiResult<()> {
    validate_reader(
        detected,
        Cursor::new(bytes),
        bytes.len() as u64,
        annotations,
        config,
    )
}

pub(in crate::visual) fn validate_reader<R: Read + Seek>(
    detected: &DetectedMedia,
    reader: R,
    length: u64,
    annotations: &[Annotation],
    config: &VisualConfig,
) -> ApiResult<()> {
    let mut source = Source {
        reader,
        remaining: 2048,
        failed: false,
    };
    let file = Span {
        start: 0,
        len: length,
    };
    let header = match detected.mime.as_str() {
        "video/webm" => webm::inspect(&mut source, file),
        "video/mp4" => mp4::inspect(&mut source, file),
        _ => None,
    };
    if source.failed {
        return Err(ApiError::internal_error());
    }
    let Some(header) = header else { return Ok(()) };
    if let Some((width, height)) = header.dimensions {
        super::check_dimensions(width, height, detected.width, detected.height)?;
    }
    if let Some(duration) = header.duration_ms {
        if duration > config.caps.max_duration_ms {
            return Err(validation_issue(
                "/media/duration_ms",
                "out_of_range",
                "Video duration exceeds the configured cap.",
            ));
        }
        for (index, note) in annotations.iter().enumerate() {
            let end = match note.time {
                Some(AnnotationTime::Point(point)) => point.at_ms,
                Some(AnnotationTime::Range(range)) => range.end_ms,
                None => continue,
            };
            if end > duration {
                return Err(validation_issue(
                    &format!("/annotations/{index}/time"),
                    "out_of_range",
                    "Timecode must not exceed the video duration.",
                ));
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Span {
    start: u64,
    len: u64,
}

impl Span {
    fn take(&mut self, len: u64) -> Option<Self> {
        let start = self.start;
        self.len = self.len.checked_sub(len)?;
        self.start = start.checked_add(len)?;
        Some(Self { start, len })
    }
}

struct Source<R> {
    reader: R,
    remaining: usize,
    // Missing metadata is optional; a failed read, even of an optional
    // field, must survive every parser fallback and abort the request.
    failed: bool,
}

impl<R: Read + Seek> Source<R> {
    fn read<'b>(&mut self, span: Span, buffer: &'b mut [u8]) -> Option<&'b [u8]> {
        let dest = buffer.get_mut(..usize::try_from(span.len).ok()?)?;
        if self.failed
            || self.reader.seek(SeekFrom::Start(span.start)).ok() != Some(span.start)
            || self.reader.read_exact(dest).is_err()
        {
            self.failed = true;
            return None;
        }
        Some(dest)
    }

    fn prefix<const N: usize>(&mut self, data: &mut Span) -> Option<[u8; N]> {
        let mut bytes = [0; N];
        self.read(data.take(N as u64)?, &mut bytes)?;
        Some(bytes)
    }
}

// Each level must parse completely, including siblings after a match. Keep
// spans only; one shared budget also bounds work across multiple tracks.
struct Fields<K>(Vec<(K, Span)>);
type NextField<R, K> = fn(&mut Source<R>, &mut Span) -> Option<(K, Span)>;

impl<K: PartialEq> Fields<K> {
    fn parse<R: Read + Seek>(
        mut data: Span,
        source: &mut Source<R>,
        next: NextField<R, K>,
    ) -> Option<Self> {
        let mut items = Vec::new();
        while data.len != 0 {
            source.remaining = source.remaining.checked_sub(1)?;
            items.push(next(source, &mut data)?);
        }
        Some(Self(items))
    }

    fn all(&self, key: K) -> impl Iterator<Item = Span> {
        self.0
            .iter()
            .filter_map(move |(k, value)| (*k == key).then_some(*value))
    }

    fn one(&self, key: K) -> Option<Span> {
        let mut found = self.all(key);
        let value = found.next()?;
        found.next().is_none().then_some(value)
    }

    fn has(&self, key: K) -> bool {
        self.all(key).next().is_some()
    }
}

fn number(bytes: &[u8]) -> Option<u64> {
    (1..=8)
        .contains(&bytes.len())
        .then(|| bytes.iter().fold(0, |n, &b| (n << 8) | u64::from(b)))
}
