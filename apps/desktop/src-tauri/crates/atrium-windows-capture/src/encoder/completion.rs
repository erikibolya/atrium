//! One marker and one finalization per writer. MF work queue threads only
//! report completion; the recording thread owns the writer and MP4 bytes.
use std::{
    ffi::c_void,
    sync::mpsc::{sync_channel, Receiver, SyncSender},
    time::{Duration, Instant},
};
use windows::{
    core::{implement, Result, HRESULT},
    Win32::{
        Foundation::E_FAIL,
        Media::MediaFoundation::{
            IMFSinkWriter, IMFSinkWriterCallback, IMFSinkWriterCallback_Impl,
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

    pub(super) fn finish(&self, writer: &IMFSinkWriter, index: u32) -> Result<()> {
        // WriteSample can return while the first sample is still queued. Wait
        // for the sink to consume everything preceding our marker, even for
        // a single frame. Share one deadline inside the probe's 8 s timeout.
        let deadline = Instant::now() + Duration::from_secs(6);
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
