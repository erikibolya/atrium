//! Control the source thread independently of the WebView and of the codec.
//! A slow native shutdown retains the handle and the desktop restart veto.

use crate::{Clip, Error};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender},
        Arc, Mutex, OnceLock,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const START_TIMEOUT: Duration = Duration::from_secs(110);
const STOP_TIMEOUT: Duration = Duration::from_secs(10);
const DISCARD_TIMEOUT: Duration = Duration::from_secs(2);

pub(super) struct Control {
    pub(super) abandoned: Arc<AtomicBool>,
    pub(super) stop: OnceLock<Instant>,
    ready: SyncSender<Result<Instant, Error>>,
}

impl Control {
    pub(super) fn channel(
        abandoned: Arc<AtomicBool>,
    ) -> (Arc<Self>, mpsc::Receiver<Result<Instant, Error>>) {
        let (ready, receive) = mpsc::sync_channel(1);
        (
            Arc::new(Self {
                abandoned,
                stop: OnceLock::new(),
                ready,
            }),
            receive,
        )
    }

    pub(super) fn check(&self) -> Result<(), Error> {
        if self.abandoned.load(Ordering::Acquire) {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    }

    pub(super) fn started(&self, deadline: Instant) -> Result<(), Error> {
        self.check()?;
        self.ready
            .try_send(Ok(deadline))
            .map_err(|_| Error::Cancelled)
    }
}

struct Job {
    control: Arc<Control>,
    thread: JoinHandle<Result<Clip, Error>>,
    deadline: Option<Instant>,
}

impl Job {
    fn discard(&self) {
        self.control.abandoned.store(true, Ordering::Release);
        self.thread.thread().unpark();
    }
}

#[derive(Default)]
pub struct Recorder(Mutex<Option<Job>>);

impl Drop for Recorder {
    fn drop(&mut self) {
        if let Some(job) = self.0.get_mut().unwrap_or_else(|e| e.into_inner()) {
            job.discard();
        }
    }
}

impl Recorder {
    #[cfg(windows)]
    pub fn supported() -> bool {
        use crate::{encoder::Encoder, frames::Frames, picker::Apartment};

        static PROBE: OnceLock<bool> = OnceLock::new();
        *PROBE.get_or_init(|| {
            let (send, receive) = mpsc::sync_channel(1);
            // Some machines lack Media Foundation. Bound the probe and never
            // block a screenshot on a hung codec or repeatedly spawn probes.
            if thread::Builder::new()
                .name("atrium-video-probe".into())
                .spawn(move || {
                    let Ok(_mta) = Apartment::worker() else {
                        return;
                    };
                    let _ = send.send(Frames::supported() && Encoder::supported());
                })
                .is_err()
            {
                return false;
            }
            receive
                .recv_timeout(Duration::from_secs(8))
                .unwrap_or(false)
        })
    }

    #[cfg(windows)]
    pub fn start(
        &self,
        settings: crate::Settings,
        abandoned: Arc<AtomicBool>,
        dispatch: impl FnOnce(crate::PickerRequest) -> Result<(), Error> + Send + 'static,
    ) -> Result<(), Error> {
        self.launch(abandoned, move |control| {
            let _mta = crate::picker::Apartment::worker()?;
            let item = crate::picker::choose(control.abandoned.clone(), dispatch)?;
            control.check()?;
            crate::record::capture(control, settings, item)
        })
    }

    fn launch(
        &self,
        abandoned: Arc<AtomicBool>,
        start: impl FnOnce(&Control) -> Result<Clip, Error> + Send + 'static,
    ) -> Result<(), Error> {
        let mut slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_some() {
            return Err(Error::Busy);
        }
        let (control, receive) = Control::channel(abandoned);
        control.check()?;
        let owner = control.clone();
        let thread = thread::Builder::new()
            .name("atrium-wgc".into())
            .spawn(move || {
                let result =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| start(&owner)))
                        .unwrap_or(Err(Error::Failed));
                if let Err(error) = &result {
                    let _ = owner.ready.try_send(Err(*error));
                }
                result
            })
            .map_err(|_| Error::Failed)?;
        let job = slot.insert(Job {
            control,
            thread,
            deadline: None,
        });
        match receive
            .recv_timeout(START_TIMEOUT)
            .unwrap_or(Err(Error::Timeout))
        {
            Ok(deadline) => {
                job.deadline = Some(deadline);
                job.control.check()
            }
            Err(error) => {
                // The caller must confirm cancellation even on a failed start.
                job.discard();
                Err(error)
            }
        }
    }

    /// Native time left after the picker, device setup and first frame.
    /// This clock is independent of the WebView's wall clock and timers.
    pub fn remaining(&self) -> Option<Duration> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .and_then(|job| job.deadline)
            .map(|deadline| deadline.saturating_duration_since(Instant::now()))
    }

    pub fn finished(&self) -> bool {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .is_some_and(|job| {
                job.thread.is_finished() || job.deadline.is_some_and(|end| Instant::now() >= end)
            })
    }

    pub fn stop(&self) -> Result<Clip, Error> {
        self.collect(false, STOP_TIMEOUT)?.ok_or(Error::Cancelled)
    }

    pub fn cancel(&self) -> Result<(), Error> {
        self.collect(true, DISCARD_TIMEOUT).map(drop)
    }

    fn collect(&self, discard: bool, timeout: Duration) -> Result<Option<Clip>, Error> {
        let mut slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let Some(job) = slot.as_ref() else {
            return Ok(None);
        };
        if discard {
            job.discard();
        } else {
            job.control.stop.get_or_init(Instant::now);
            job.thread.thread().unpark();
        }
        let until = Instant::now() + timeout;
        while !job.thread.is_finished() {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                // Keep the worker until a later stop/discard confirms release.
                return Err(Error::Busy);
            }
            thread::sleep(left.min(Duration::from_millis(5)));
        }
        let job = slot.take().ok_or(Error::Failed)?;
        let outcome = job.thread.join().unwrap_or(Err(Error::Failed));
        if discard {
            return Ok(None);
        }
        job.control.check()?;
        match outcome {
            // Busy is reserved for an unconfirmed shutdown.
            Err(Error::Busy) => Err(Error::Failed),
            other => other.map(Some),
        }
    }
}

#[cfg(test)]
mod tests;
