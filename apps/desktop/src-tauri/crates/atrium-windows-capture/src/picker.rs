//! Start the system picker on the window's UI thread. Only the worker waits
//! for the agile operation. No HWND, source list or item crosses the IPC API.

mod lifecycle;
use crate::Error;
use lifecycle::{Consent, Operation, Status, Ticket};
use std::{
    marker::PhantomData,
    rc::Rc,
    sync::{atomic::AtomicBool, Arc},
    time::{Duration, Instant},
};
use windows::{
    core::Interface,
    Graphics::Capture::{GraphicsCaptureItem, GraphicsCapturePicker},
    Win32::{
        Foundation::HWND,
        System::WinRT::{
            RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED, RO_INIT_SINGLETHREADED,
            RO_INIT_TYPE,
        },
        UI::{
            Shell::IInitializeWithWindow,
            WindowsAndMessaging::{GetWindowThreadProcessId, IsWindowVisible},
        },
    },
};
use windows_future::{AsyncStatus, IAsyncOperation};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;

const WAIT: Duration = Duration::from_secs(90);

// Each successful RoInitialize, including S_FALSE, needs one matching
// RoUninitialize on that thread. The marker makes the guard !Send and !Sync.
pub(crate) struct Apartment(PhantomData<Rc<()>>);

impl Apartment {
    fn new(model: RO_INIT_TYPE) -> Result<Self, Error> {
        // SAFETY: the model is fixed for the calling thread; a conflicting
        // existing apartment fails without creating a guard.
        unsafe { RoInitialize(model) }.map_err(|_| Error::Unavailable)?;
        Ok(Self(PhantomData))
    }

    pub(crate) fn worker() -> Result<Self, Error> {
        Self::new(RO_INIT_MULTITHREADED)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: the guard can only be dropped on the initializing thread.
        unsafe { RoUninitialize() };
    }
}

struct Dialog {
    operation: IAsyncOperation<GraphicsCaptureItem>,
    _picker: GraphicsCapturePicker,
}

impl Dialog {
    fn open(owner: isize, consent: &Consent) -> Result<Self, Error> {
        let hwnd = HWND(owner as *mut _);
        // SAFETY: these APIs validate a native window value. Require the exact
        // UI thread that owns it. This excludes foreign and stale handles.
        if owner == 0
            || unsafe { GetWindowThreadProcessId(hwnd, None) != GetCurrentThreadId() }
            || !unsafe { IsWindowVisible(hwnd) }.as_bool()
        {
            return Err(Error::Cancelled);
        }
        let picker = GraphicsCapturePicker::new().map_err(|_| Error::Unavailable)?;
        let init: IInitializeWithWindow = picker.cast().map_err(|_| Error::Unavailable)?;
        // SAFETY: the owning window's UI thread is still running this callback.
        unsafe { init.Initialize(hwnd) }.map_err(|_| Error::Unavailable)?;
        consent.remaining()?;
        let operation = picker.PickSingleItemAsync().map_err(|_| Error::Failed)?;
        Ok(Self {
            operation,
            _picker: picker,
        })
    }
}

impl Operation for Dialog {
    type Item = GraphicsCaptureItem;

    fn status(&self) -> Result<Status, Error> {
        match self.operation.Status() {
            Ok(AsyncStatus::Started) => Ok(Status::Started),
            Ok(AsyncStatus::Canceled) => Ok(Status::Canceled),
            Ok(AsyncStatus::Completed) => Ok(Status::Completed),
            Ok(AsyncStatus::Error) => Ok(Status::Failed),
            _ => Err(Error::Failed),
        }
    }

    fn cancel(&self) -> Result<(), Error> {
        self.operation.Cancel().map_err(|_| Error::Failed)
    }

    fn result(&self) -> Result<Self::Item, Error> {
        // A dismissed picker completes with S_OK and a null item.
        self.operation.GetResults().map_err(|error| {
            if error.code().is_ok() {
                Error::Cancelled
            } else {
                Error::Failed
            }
        })
    }

    fn close(&self) -> Result<(), Error> {
        self.operation.Close().map_err(|_| Error::Failed)
    }
}

/// A single-use request created on the recording thread. The shell can
/// present it only via the initiating WebviewWindow's native UI dispatcher.
pub struct PickerRequest(Ticket<Dialog>);

impl PickerRequest {
    pub fn present(self, owner: isize) {
        let apartment = Apartment::new(RO_INIT_SINGLETHREADED);
        self.0.present(|consent| {
            apartment.as_ref().map_err(|e| *e)?;
            Dialog::open(owner, consent)
        });
    }
}

pub(crate) fn choose(
    abandoned: Arc<AtomicBool>,
    dispatch: impl FnOnce(PickerRequest) -> Result<(), Error>,
) -> Result<GraphicsCaptureItem, Error> {
    let consent = Consent {
        abandoned,
        deadline: Instant::now() + WAIT,
    };
    lifecycle::choose(
        consent,
        |ticket| dispatch(PickerRequest(ticket)),
        std::thread::park_timeout,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_absent_or_abandoned_window_never_opens_a_picker() {
        let gone = Arc::new(AtomicBool::new(true));
        assert_eq!(
            choose(gone, |_| panic!("unexpected dispatch")).unwrap_err(),
            Error::Cancelled
        );
        let consent = Consent {
            abandoned: Arc::new(AtomicBool::new(false)),
            deadline: Instant::now(),
        };
        assert_eq!(Dialog::open(0, &consent).err(), Some(Error::Cancelled));
        assert_eq!(consent.remaining(), Err(Error::Timeout));
    }
}
