//! Memory-backed MP4 stream. The muxer can seek back to patch earlier boxes.
#![cfg(any(windows, test))]

use crate::{Error, MAX_BYTES};
use std::sync::{Arc, Mutex};

#[cfg(windows)]
mod com;
#[cfg(windows)]
pub use com::new;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    Full,
    InvalidSeek,
    #[cfg(windows)]
    InvalidPointer,
    Failed,
    Closed,
}

type Result<T> = std::result::Result<T, Fault>;

#[derive(Default)]
struct Buffer {
    bytes: Vec<u8>,
    position: usize,
}

enum Origin {
    Start,
    Current,
    End,
}

impl Buffer {
    fn seek(&mut self, origin: Origin, offset: i64) -> Result<usize> {
        let base = match origin {
            Origin::Start => 0,
            Origin::Current => self.position,
            Origin::End => self.bytes.len(),
        };
        let next = (base as i64).checked_add(offset).ok_or(Fault::Full)?;
        if next < 0 {
            return Err(Fault::InvalidSeek);
        }
        if next > MAX_BYTES as i64 {
            return Err(Fault::Full);
        }
        self.position = next as usize;
        Ok(self.position)
    }

    fn resize(&mut self, size: u64) -> Result<()> {
        if size > MAX_BYTES as u64 {
            return Err(Fault::Full);
        }
        let size = size as usize;
        if size > self.bytes.capacity() {
            // Grow geometrically, but never request capacity above the recording cap.
            let target = size.max(self.bytes.capacity().saturating_mul(2).min(MAX_BYTES));
            self.bytes
                .try_reserve_exact(target - self.bytes.len())
                .map_err(|_| Fault::Failed)?;
        }
        self.bytes.resize(size, 0);
        Ok(())
    }

    fn write(&mut self, count: usize, copy: impl FnOnce(&mut [u8])) -> Result<()> {
        if count == 0 {
            return Ok(());
        }
        let end = self.position.checked_add(count).ok_or(Fault::Full)?;
        if end > self.bytes.len() {
            self.resize(end as u64)?;
        }
        copy(&mut self.bytes[self.position..end]);
        self.position = end;
        Ok(())
    }

    fn read(&mut self, count: usize) -> &[u8] {
        let start = self.position;
        let available = self.bytes.get(start..).unwrap_or_default();
        let n = count.min(available.len());
        self.position += n;
        &available[..n]
    }
}

#[derive(Clone)]
struct Shared(Arc<Mutex<Result<Buffer>>>);

/// Unique recipient. Call only after the muxer successfully finalizes.
pub struct Output(Shared);

fn pair() -> (Shared, Output) {
    let shared = Shared(Arc::new(Mutex::new(Ok(Buffer::default()))));
    (shared.clone(), Output(shared))
}

impl Shared {
    fn access<T>(&self, op: impl FnOnce(&mut Buffer) -> Result<T>) -> Result<T> {
        // Keep the guard inside the unwind boundary: a panic poisons the lock
        // before any other caller (including finish) can observe partial data.
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut state = self.0.lock().map_err(|_| Fault::Failed)?;
            let buffer = state.as_mut().map_err(|e| *e)?;
            let result = op(buffer);
            if let Err(fault) = &result {
                *state = Err(*fault);
            }
            result
        }))
        .unwrap_or(Err(Fault::Failed))
    }

    fn close(&self) -> Result<Buffer> {
        let mut state = self.0.lock().map_err(|_| Fault::Failed)?;
        std::mem::replace(&mut *state, Err(Fault::Closed))
    }
}

impl Output {
    pub fn finish(self) -> std::result::Result<Vec<u8>, Error> {
        match self.0.close() {
            Ok(buffer) if !buffer.bytes.is_empty() => Ok(buffer.bytes),
            Err(Fault::Full) => Err(Error::TooLarge),
            _ => Err(Error::Failed),
        }
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        let _ = self.0.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(stream: &Shared, bytes: &[u8]) -> Result<()> {
        stream.access(|b| b.write(bytes.len(), |dst| dst.copy_from_slice(bytes)))
    }

    #[test]
    fn patch_header_and_read_short_without_moving_past_eof() {
        let (s, out) = pair();
        write(&s, b"0000mdatabc").unwrap();
        s.access(|b| {
            assert_eq!(b.seek(Origin::End, -11)?, 0);
            b.write(4, |dst| dst.copy_from_slice(&11_u32.to_be_bytes()))?;
            assert_eq!(b.read(4), b"mdat");
            assert_eq!(b.read(usize::MAX), b"abc");
            assert!(b.read(1).is_empty());
            assert_eq!(b.seek(Origin::Current, 0)?, 11);
            Ok(())
        })
        .unwrap();
        assert_eq!(out.finish().unwrap(), b"\0\0\0\x0bmdatabc");
        assert_eq!(write(&s, b"late"), Err(Fault::Closed));
        assert_eq!(s.access(|b| b.resize(1)), Err(Fault::Closed));
    }

    #[test]
    fn shrink_preserves_position_and_regrowth_never_exposes_discarded_bytes() {
        let (s, out) = pair();
        write(&s, b"abcdef").unwrap();
        s.access(|b| {
            b.resize(2)?;
            assert!(b.read(10).is_empty());
            b.write(0, |_| panic!())?;
            assert_eq!(b.bytes.len(), 2);
            assert_eq!(b.position, 6);
            b.write(1, |dst| dst[0] = 9)?;
            b.resize(8)
        })
        .unwrap();
        assert_eq!(out.finish().unwrap(), [97, 98, 0, 0, 0, 0, 9, 0]);
    }

    #[test]
    fn exact_limit_is_valid() {
        let (s, out) = pair();
        s.access(|b| {
            b.resize(MAX_BYTES as u64)?;
            b.seek(Origin::Start, MAX_BYTES as i64 - 1)?;
            b.write(1, |dst| dst[0] = 42)?;
            assert_eq!(b.seek(Origin::Current, 0)?, MAX_BYTES);
            Ok(())
        })
        .unwrap();
        let bytes = out.finish().unwrap();
        assert_eq!(bytes.len(), MAX_BYTES);
        assert_eq!(&bytes[MAX_BYTES - 2..], &[0, 42]);
    }

    #[test]
    fn bounds_fail_before_copy_and_poison_even_a_valid_prefix() {
        for op in [
            (|b: &mut Buffer| b.resize(MAX_BYTES as u64 + 1)) as fn(&mut Buffer) -> Result<()>,
            |b| b.resize(u64::MAX),
            |b| b.seek(Origin::Start, MAX_BYTES as i64 + 1).map(drop),
            |b| b.seek(Origin::Current, i64::MAX).map(drop),
            |b| b.seek(Origin::End, MAX_BYTES as i64).map(drop),
            |b| b.write(usize::MAX, |_| panic!()),
            |b| b.write(MAX_BYTES, |_| panic!()),
            |b| {
                b.seek(Origin::Start, MAX_BYTES as i64)?;
                assert!(b.read(1).is_empty());
                b.write(1, |_| panic!())
            },
        ] {
            let (s, out) = pair();
            write(&s, b"x").unwrap();
            assert_eq!(s.access(op), Err(Fault::Full));
            assert_eq!(write(&s, b"y"), Err(Fault::Full));
            assert_eq!(out.finish(), Err(Error::TooLarge));
        }
    }

    #[test]
    fn invalid_seek_empty_and_abandoned_output() {
        assert_eq!(pair().1.finish(), Err(Error::Failed));
        let (s, out) = pair();
        drop(out);
        assert_eq!(write(&s, b"x"), Err(Fault::Closed));
        let (s, out) = pair();
        write(&s, b"x").unwrap();
        assert_eq!(
            s.access(|b| b.seek(Origin::End, i64::MIN)),
            Err(Fault::InvalidSeek)
        );
        assert_eq!(out.finish(), Err(Error::Failed));
    }

    #[test]
    fn panic_during_copy_never_publishes_partial_data() {
        let (s, out) = pair();
        assert_eq!(
            s.access(|b| b.write(2, |dst| {
                dst[0] = 1;
                panic!("interrupted");
            })),
            Err(Fault::Failed)
        );
        assert_eq!(write(&s, b"x"), Err(Fault::Failed));
        assert_eq!(out.finish(), Err(Error::Failed));
    }

    #[test]
    fn racing_writes_are_either_complete_or_rejected() {
        let (s, out) = pair();
        write(&s, b"!").unwrap();
        let gate = Arc::new(std::sync::Barrier::new(9));
        let threads: Vec<_> = (1..=8)
            .map(|id| {
                let s = s.clone();
                let gate = gate.clone();
                std::thread::spawn(move || {
                    gate.wait();
                    (id, write(&s, &[id; 32]))
                })
            })
            .collect();
        gate.wait();
        let bytes = out.finish().unwrap();
        assert_eq!(bytes[0], b'!');
        let mut accepted = Vec::new();
        for thread in threads {
            match thread.join().unwrap() {
                (id, Ok(())) => accepted.push(id),
                (_, Err(Fault::Closed)) => (),
                other => panic!("{other:?}"),
            }
        }
        let mut actual: Vec<_> = bytes[1..]
            .chunks(32)
            .map(|chunk| {
                assert_eq!(chunk, [chunk[0]; 32]);
                chunk[0]
            })
            .collect();
        actual.sort_unstable();
        assert_eq!(actual, accepted);
    }
}
