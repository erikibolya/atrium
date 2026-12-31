use super::{CaptureCommandError, CaptureResult, Page, Runtime};

struct Restore<F: Fn()>(F);

impl<F: Fn()> Drop for Restore<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

fn failed() -> CaptureCommandError {
    CaptureCommandError::new("capture_failed", "Could not hide Capture.")
}

fn hide<F: Fn()>(
    mode: &str,
    flush: Option<fn() -> CaptureResult<()>>,
    visible: impl Fn() -> CaptureResult<bool>,
    conceal: impl FnOnce() -> CaptureResult<()>,
    restore: F,
) -> CaptureResult<Option<Restore<F>>> {
    // Windows captures a selected HWND directly. The Linux portal still
    // requires the invoking window to be hidden for every picker mode.
    if flush.is_some() && mode == "window" {
        return Ok(None);
    }
    if !visible()? {
        return Err(failed());
    }
    conceal()?;
    let restore = Restore(restore);
    if let Some(flush) = flush {
        // hide() can enqueue work. Confirm the transition before waiting
        // for DWM and reject a window presented again during the flush.
        if visible()? {
            return Err(failed());
        }
        flush()?;
        if visible()? {
            return Err(failed());
        }
    }
    Ok(Some(restore))
}

pub(super) fn snapshot<R: Runtime>(
    page: &Page<R>,
    request: &super::SnapshotRequest,
) -> CaptureResult<super::CaptureSnapshotView> {
    use tauri::Manager;
    let window = &page.window;
    let state = window.state::<super::CaptureState>();
    let visible = || window.is_visible().map_err(|_| failed());
    let interrupted = std::cell::Cell::new(false);
    let image = state.capture_snapshot_with(request, || {
        let restore = hide(
            &request.mode,
            #[cfg(windows)]
            Some(crate::capture::windows::flush_compositor),
            #[cfg(target_os = "linux")]
            None,
            visible,
            || {
                page.check()?;
                window.hide().map_err(|_| failed())
            },
            || {
                // A tray action may have brought the window back during
                // BitBlt. Discard the frame before returning any pixels.
                if cfg!(windows) && visible().unwrap_or(true) {
                    interrupted.set(true);
                }
                if page.current() && window.show().is_ok() && page.check().is_ok() {
                    let _ = window.set_focus();
                }
            },
        )?;
        page.check()?;
        Ok(restore)
    })?;
    if interrupted.get() {
        return Err(failed());
    }
    Ok(image)
}

#[test]
fn windows_hides_only_desktop_pixels_and_restores_even_if_composition_fails() {
    use std::cell::Cell;
    let visible = Cell::new(true);
    let start = |mode, flush| {
        hide(
            mode,
            Some(flush),
            || Ok(visible.get()),
            || {
                visible.set(false);
                Ok(())
            },
            || visible.set(true),
        )
    };
    for mode in ["screen", "region"] {
        let guard = start(mode, || Ok(())).unwrap();
        assert!(!visible.get());
        drop(guard);
        assert!(visible.get());
        assert!(start(mode, || Err(failed())).is_err());
        assert!(visible.get());
    }
    assert!(start("window", || panic!("unexpected flush"))
        .unwrap()
        .is_none());
    assert!(visible.get());
    visible.set(false);
    assert!(start("screen", || Ok(())).is_err());
    assert!(!visible.get());
}
