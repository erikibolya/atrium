use crate::Error;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError},
        Arc,
    },
    time::{Duration, Instant},
};

const POLL: Duration = Duration::from_millis(32);

#[derive(Clone)]
pub(super) struct Consent {
    pub abandoned: Arc<AtomicBool>,
    pub deadline: Instant,
}

impl Consent {
    pub fn remaining(&self) -> Result<Duration, Error> {
        if self.abandoned.load(Ordering::Acquire) {
            return Err(Error::Cancelled);
        }
        let left = self.deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(Error::Timeout);
        }
        Ok(left.min(POLL))
    }
}

pub(super) enum Status {
    Started,
    Completed,
    Canceled,
    Failed,
}

pub(super) trait Operation {
    type Item;
    fn status(&self) -> Result<Status, Error>;
    fn cancel(&self) -> Result<(), Error>;
    fn result(&self) -> Result<Self::Item, Error>;
    fn close(&self) -> Result<(), Error>;
}

pub(super) struct Ticket<T> {
    consent: Consent,
    claimed: Arc<AtomicBool>,
    reply: mpsc::SyncSender<Result<T, Error>>,
}

impl<T> Ticket<T> {
    pub fn present(self, open: impl FnOnce(&Consent) -> Result<T, Error>) {
        // Exactly one side wins: UI commits to a reply or the worker revokes
        // an undelivered callback. Never hold a lock across the native call.
        if !self.claimed.swap(true, Ordering::AcqRel) {
            // One sender, one slot. The UI never waits for the worker.
            let _ = self
                .reply
                .send(self.consent.remaining().and_then(|_| open(&self.consent)));
        }
    }
}

pub(super) fn choose<T: Operation>(
    consent: Consent,
    dispatch: impl FnOnce(Ticket<T>) -> Result<(), Error>,
    park: impl Fn(Duration),
) -> Result<T::Item, Error> {
    consent.remaining()?;
    let (reply, result) = mpsc::sync_channel(1);
    let claimed = Arc::new(AtomicBool::new(false));
    let ticket = Ticket {
        consent: consent.clone(),
        claimed: claimed.clone(),
        reply,
    };
    // Even a dispatcher that fails after posting must not strand a dialog.
    let dispatched = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| dispatch(ticket)))
        .unwrap_or(Err(Error::Failed));
    let dialog = loop {
        match dispatched.and_then(|_| consent.remaining()) {
            Ok(delay) => match result.recv_timeout(delay) {
                Ok(dialog) => break dialog?,
                Err(RecvTimeoutError::Disconnected) => return Err(Error::Cancelled),
                Err(RecvTimeoutError::Timeout) => (),
            },
            Err(error) => {
                if !claimed.swap(true, Ordering::AcqRel) {
                    return Err(error);
                }
                // Only a running present() can have claimed this ticket. Its
                // unique sender disconnects even if the opening callback unwinds.
                let dialog = result.recv().map_err(|_| error)?.map_err(|_| error)?;
                return wait(dialog, &consent, Some(error), park);
            }
        }
    };
    wait(dialog, &consent, None, park)
}

fn wait<T: Operation>(
    dialog: T,
    consent: &Consent,
    mut discard: Option<Error>,
    park: impl Fn(Duration),
) -> Result<T::Item, Error> {
    // Only the MTA worker touches the operation after handoff. Cancel is
    // advisory. Keep the reservation until a terminal status is observed.
    let mut requested = false;
    let mut retry = POLL;
    let item = loop {
        let status = dialog.status();
        let remaining = consent.remaining();
        discard = discard
            .or(remaining.err())
            .or(status.as_ref().err().copied());
        match status {
            Ok(Status::Completed) => break discard.map_or_else(|| dialog.result(), Err),
            Ok(Status::Canceled) => break Err(discard.unwrap_or(Error::Cancelled)),
            Ok(Status::Failed) => break Err(discard.unwrap_or(Error::Failed)),
            Ok(Status::Started) | Err(_) => (),
        }
        if discard.is_some() {
            if !requested {
                requested = dialog.cancel().is_ok();
            }
            park(retry);
            retry = (retry * 2).min(Duration::from_secs(1));
        } else {
            park(remaining?);
        }
    };
    let closed = dialog.close();
    let item = item?;
    closed?;
    consent.remaining()?;
    Ok(item)
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
