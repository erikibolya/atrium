#[cfg(windows)]
mod capture;
#[cfg(windows)]
pub use capture::Frames;

#[cfg(any(windows, test))]
pub(crate) fn map_failure(still_drawing: bool) -> Result<Option<Vec<u8>>, crate::Error> {
    if still_drawing {
        Ok(None)
    } else {
        Err(crate::Error::Failed)
    }
}

#[cfg(any(windows, test))]
mod latest {
    use crate::Error;

    pub(super) const POOL_SIZE: i32 = 2;

    // Keep at most one checked-out surface across polls. Retain the timestamp
    // even after submission so a late delivery cannot rewind a static source.
    pub(super) struct Latest<T> {
        timestamp: Option<i64>,
        frame: Option<T>,
    }

    impl<T> Latest<T> {
        pub(super) fn new() -> Self {
            Self {
                timestamp: None,
                frame: None,
            }
        }

        pub(super) fn refresh(
            &mut self,
            mut dequeue: impl FnMut() -> Result<Option<(i64, T)>, Error>,
        ) -> Result<(), Error> {
            for _ in 0..POOL_SIZE {
                let Some((time, frame)) = dequeue()? else {
                    break;
                };
                if time < 0 {
                    return Err(Error::Failed);
                }
                if self.timestamp.is_none_or(|last| time > last) {
                    self.timestamp = Some(time);
                    self.frame = Some(frame);
                }
            }
            Ok(())
        }

        pub(super) fn take(&mut self) -> Option<T> {
            self.frame.take()
        }
    }

    #[test]
    fn bounded_drain_preserves_latest_update_across_empty_and_stale_polls() {
        let mut latest = Latest::new();
        let mut queue = [(2, 'b'), (4, 'd'), (3, 'c')].into_iter();
        latest.refresh(|| Ok(queue.next())).unwrap();
        assert_eq!(queue.len(), 1);
        latest.refresh(|| Ok(queue.next())).unwrap();
        latest.refresh(|| Ok(None)).unwrap();
        assert_eq!(latest.take(), Some('d'));
        latest.refresh(|| Ok(Some((4, 'x')))).unwrap();
        assert_eq!(latest.take(), None);
        assert_eq!(latest.refresh(|| Ok(Some((-1, 'x')))), Err(Error::Failed));
    }
}

#[cfg(any(windows, test))]
mod pixels {
    use crate::{Error, MAX_SOURCE_EDGE, MAX_SOURCE_PIXELS};

    pub(super) fn size(width: i32, height: i32) -> Result<(u32, u32), Error> {
        if width <= 0 || height <= 0 {
            return Err(Error::SourceLost);
        }
        let (w, h) = (width as u32, height as u32);
        if w > MAX_SOURCE_EDGE
            || h > MAX_SOURCE_EDGE
            || u64::from(w) * u64::from(h) > MAX_SOURCE_PIXELS
        {
            return Err(Error::TooLarge);
        }
        Ok((w, h))
    }

    /// # Safety
    /// `size` must be validated above. For a valid pitch, `base` must point
    /// into one live, readable mapping with `height` rows, each initialized
    /// for the first `width * 4` bytes. Padding may be uninitialized.
    pub(super) unsafe fn compact(
        base: *const u8,
        pitch: usize,
        size: (u32, u32),
    ) -> Result<Vec<u8>, Error> {
        let row = size.0 as usize * 4;
        let rows = size.1 as usize;
        let span = pitch
            .checked_mul(rows - 1)
            .and_then(|n| n.checked_add(row))
            .ok_or(Error::Failed)?;
        if base.is_null() || pitch < row || span > isize::MAX as usize {
            return Err(Error::Failed);
        }
        // The source pixel cap also bounds the packed length on 32-bit targets.
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(row * rows)
            .map_err(|_| Error::Failed)?;
        for y in 0..rows {
            // SAFETY: the checked span covers the last visible byte. Borrow
            // only initialized pixels, never the gap between adjacent rows.
            let visible = unsafe { std::slice::from_raw_parts(base.add(y * pitch), row) };
            bytes.extend_from_slice(visible);
        }
        Ok(bytes)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn limits_before_allocation() {
            for dimensions in [(0, 1), (1, -1), (i32::MIN, 1)] {
                assert_eq!(size(dimensions.0, dimensions.1), Err(Error::SourceLost));
            }
            assert_eq!(size(4096, 2160), Ok((4096, 2160)));
            assert_eq!(size(8192, 1), Ok((8192, 1)));
            for (w, h) in [(8193, 1), (1, 8193), (4096, 2161), (i32::MAX, i32::MAX)] {
                assert_eq!(size(w, h), Err(Error::TooLarge));
            }
        }

        #[test]
        fn top_down_bgra_without_padding_or_trailing_slack() {
            let data = [1u8, 2, 3, 4, 255, 255, 255, 255, 5, 6, 7, 8];
            // SAFETY: two complete pixels at offsets 0 and 8.
            let packed = unsafe { compact(data.as_ptr(), 8, (1, 2)) }.unwrap();
            assert_eq!(packed, [1, 2, 3, 4, 5, 6, 7, 8]);
            for pitch in [0, 3, usize::MAX, isize::MAX as usize] {
                // SAFETY: invalid pitches must be rejected before dereferencing.
                assert_eq!(
                    unsafe { compact(data.as_ptr(), pitch, (1, 2)) },
                    Err(Error::Failed)
                );
            }
        }
    }
}
