//! One marker and one finalization per writer. MF work queue threads only
//! report completion; the recording thread owns the writer and MP4 bytes.
use std::{
    ffi::c_void,
    sync::mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender},
    time::{Duration, Instant},
};
use windows::{
    core::{implement, Result, HRESULT},
    Win32::{
        Foundation::E_FAIL,
        Media::MediaFoundation::{
            IMFSinkWriter, IMFSinkWriterCallback, IMFSinkWriterCallback_Impl,
            MF_SINK_WRITER_STATISTICS,
        },
    },
};

enum Event {
    Marker(u32),
    Finalized(HRESULT),
}

#[implement(IMFSinkWriterCallback)]
struct Callback {
    events: SyncSender<Event>,
}

impl IMFSinkWriterCallback_Impl for Callback_Impl {
    fn OnMarker(&self, index: u32, _: *const c_void) -> Result<()> {
        let _ = self.events.try_send(Event::Marker(index));
        Ok(())
    }

    fn OnFinalize(&self, status: HRESULT) -> Result<()> {
        let _ = self.events.try_send(Event::Finalized(status));
        Ok(())
    }
}

pub(super) struct Completion(Receiver<Event>);

fn statistics(writer: &IMFSinkWriter, index: u32) -> Result<MF_SINK_WRITER_STATISTICS> {
    let mut stats = MF_SINK_WRITER_STATISTICS {
        cb: std::mem::size_of::<MF_SINK_WRITER_STATISTICS>() as u32,
        ..Default::default()
    };
    // SAFETY: the live writer owns this stream; cb describes the output buffer.
    mf!("GetStatistics", unsafe {
        writer.GetStatistics(index, &mut stats)
    })?;
    Ok(stats)
}

impl Completion {
    pub(super) fn channel() -> (IMFSinkWriterCallback, Self) {
        let (events, receiver) = sync_channel(2);
        (Callback { events }.into(), Self(receiver))
    }

    fn receive(&self, deadline: Instant) -> Result<Event> {
        self.0
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .map_err(|_| E_FAIL.into())
    }

    fn wait_for_samples(
        &self,
        submitted: u64,
        deadline: Instant,
        mut read: impl FnMut() -> Result<MF_SINK_WRITER_STATISTICS>,
    ) -> Result<()> {
        // A marker can reach the MP4 sink while the encoder still holds the
        // first frame. Count actual ProcessSample calls before placing it.
        // PTS zero is valid, including for the last sample of a short clip.
        let mut interval = Duration::from_millis(1);
        loop {
            let stats = read()?;
            let processed = stats.qwNumSamplesProcessed;
            let left = deadline.saturating_duration_since(Instant::now());
            #[cfg(test)]
            if interval == Duration::from_millis(1) || processed == submitted || left.is_zero() {
                eprintln!(
                    "MF before marker: submitted {submitted}, received {}, encoded {}, processed {processed}, queued {} bytes, sink requests {}",
                    stats.qwNumSamplesReceived, stats.qwNumSamplesEncoded,
                    stats.dwByteCountQueued, stats.dwNumOutstandingSinkSampleRequests
                );
            }
            if submitted == 0 || processed > submitted || left.is_zero() {
                return Err(E_FAIL.into());
            }
            if processed == submitted {
                return Ok(());
            }
            // MF has no per-sample callback. Back off between observations,
            // rejecting an early callback or loss of the writer immediately.
            match self.0.recv_timeout(interval.min(left)) {
                Err(RecvTimeoutError::Timeout) => {
                    interval = (interval * 2).min(Duration::from_millis(16));
                }
                _ => return Err(E_FAIL.into()),
            }
        }
    }

    pub(super) fn finish(&self, writer: &IMFSinkWriter, index: u32, submitted: u64) -> Result<()> {
        // Share one deadline inside the probe's 8 s timeout.
        let deadline = Instant::now() + Duration::from_secs(6);
        mf!(
            "wait for sink samples",
            self.wait_for_samples(submitted, deadline, || statistics(writer, index))
        )?;
        // SAFETY: BeginWriting succeeded for this stream. No context pointer
        // or borrowed Rust state is handed to the callback.
        mf!("PlaceMarker", unsafe {
            writer.PlaceMarker(index, std::ptr::null())
        })?;
        self.after_marker(index, deadline, || {
            // SAFETY: the writer remains live through OnFinalize. Finalize
            // places the end-of-segment marker itself.
            mf!("Finalize", unsafe { writer.Finalize() })
        })
    }

    fn after_marker(
        &self,
        index: u32,
        deadline: Instant,
        finalize: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        match mf!("OnMarker", self.receive(deadline))? {
            Event::Marker(stream) if stream == index => finalize()?,
            _ => return Err(E_FAIL.into()),
        }
        match mf!("wait for OnFinalize", self.receive(deadline))? {
            Event::Finalized(status) => mf!("OnFinalize", status.ok()),
            Event::Marker(_) => Err(E_FAIL.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::S_OK;

    #[test]
    fn encoded_samples_must_reach_the_sink_before_the_marker() {
        let (_callback, completion) = Completion::channel();
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut counts = [0, 1, 2].into_iter();
        let sample = |processed| MF_SINK_WRITER_STATISTICS {
            qwNumSamplesReceived: 2,
            qwNumSamplesEncoded: 2,
            qwNumSamplesProcessed: processed,
            ..Default::default()
        };
        completion
            .wait_for_samples(2, deadline, || Ok(sample(counts.next().unwrap())))
            .unwrap();
        assert_eq!(counts.next(), None);
        assert!(completion
            .wait_for_samples(2, Instant::now(), || Ok(sample(0)))
            .is_err());
        assert!(completion
            .wait_for_samples(2, deadline, || Ok(sample(3)))
            .is_err());
        assert!(completion
            .wait_for_samples(2, deadline, || Err(E_FAIL.into()))
            .is_err());
    }

    #[test]
    fn only_a_matching_marker_can_start_finalization() {
        for event in [None, Some(Event::Marker(1)), Some(Event::Finalized(S_OK))] {
            let (send, receive) = sync_channel(2);
            if let Some(event) = event {
                send.send(event).unwrap();
            }
            assert!(Completion(receive)
                .after_marker(0, Instant::now(), || panic!("early finalization"))
                .is_err());
        }
    }

    #[test]
    fn finalization_requires_the_callback_result_even_if_the_call_succeeds() {
        for status in [None, Some(E_FAIL), Some(S_OK)] {
            let (callback, completion) = Completion::channel();
            // SAFETY: exercise our live COM callback with an unused null context.
            unsafe { callback.OnMarker(0, std::ptr::null()).unwrap() };
            let result = completion.after_marker(0, Instant::now(), || {
                if let Some(status) = status {
                    // SAFETY: the callback is still owned by this test.
                    unsafe { callback.OnFinalize(status)? };
                }
                Ok(())
            });
            assert_eq!(result.is_ok(), status == Some(S_OK));
        }
    }
}
