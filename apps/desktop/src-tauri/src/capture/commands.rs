//! Thin Tauri command wrappers over [`CaptureState`] and authenticated upload helpers.
//!
//! Registration snippet for `apps/desktop/src-tauri/src/lib.rs`:
//! - `pub mod capture;`
//! - `app.manage(capture::CaptureState::new(app_data_dir));` in `setup`
//! - add the `capture_*` commands below to `tauri::generate_handler![...]`.
//!
//! Capabilities stay `core:default` only: custom app commands do not need plugin permissions.

use serde_json::Value;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, OnceLock,
};
use tauri::{AppHandle, Listener, Manager, Runtime, State, WebviewWindow};

use super::drafts::{DraftSummaryView, SavedDraftView, StudyOperation, StudyRequestView};
use super::error::{CaptureCommandError, CaptureResult};
use super::hotkey::HotkeyStatus;
use super::media::{
    CaptureCapabilities, CaptureSnapshotView, CaptureSourceInfo, CaptureThumbnailView,
    SnapshotRequest, ThumbnailRequest, VideoStartRequest, VideoStatusView,
};
use super::upload::{self, UploadRequest};
use super::{media::CaptureVideoResultView, CaptureState};
use crate::identity::AccountScope;
use crate::BackendState;

#[cfg(test)]
mod tests;
#[cfg(any(windows, target_os = "linux"))]
mod visibility;

#[derive(Default)]
struct PendingCommands {
    auth: OnceLock<Arc<AtomicU64>>,
    hotkeys: Arc<tokio::sync::Mutex<()>>,
}

struct Page<R: Runtime> {
    window: WebviewWindow<R>,
    id: String,
    auth: Arc<AtomicU64>,
    generation: u64,
}

impl<R: Runtime> Page<R> {
    fn new(window: WebviewWindow<R>) -> Self {
        if window.try_state::<PendingCommands>().is_none() {
            window.manage(PendingCommands::default());
        }
        // A logout or profile switch need not reload the WebView. Install
        // one app-wide listener without retaining the app or any windows.
        let pending = window.state::<PendingCommands>();
        let auth = pending
            .auth
            .get_or_init(|| {
                let generation = Arc::new(AtomicU64::default());
                let changed = generation.clone();
                window
                    .app_handle()
                    .listen("atrium://auth-changed", move |_| {
                        changed.fetch_add(1, Ordering::SeqCst);
                    });
                generation
            })
            .clone();
        let generation = auth.load(Ordering::SeqCst);
        let id = window.state::<CaptureState>().page_id(window.label());
        Self {
            window,
            id,
            auth,
            generation,
        }
    }

    fn current(&self) -> bool {
        !self.window.state::<BackendState>().is_exit_requested()
            && self
                .window
                .state::<CaptureState>()
                .current_page(self.window.label(), &self.id)
    }

    fn check(&self) -> CaptureResult<()> {
        if !self.current() || self.auth.load(Ordering::SeqCst) != self.generation {
            return Err(CaptureCommandError::new(
                "capture_cancelled",
                "The capture page is no longer active.",
            ));
        }
        Ok(())
    }
}

// Keep the UI and async executor responsive while waiting for consent,
// a frame or the final recording trailer.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> CaptureResult<T> + Send + 'static,
) -> CaptureResult<T> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|_| CaptureCommandError::new("capture_failed", "Capture failed."))?
}

/// The page identity stays in the IPC adapter and never becomes draft data.
#[derive(serde::Serialize)]
pub struct WindowCapabilities {
    #[serde(flatten)]
    capabilities: CaptureCapabilities,
    capture_page_id: String,
}

#[tauri::command]
pub async fn capture_capabilities<R: Runtime>(
    window: WebviewWindow<R>,
) -> CaptureResult<WindowCapabilities> {
    let capture_page_id = window.state::<CaptureState>().page_id(window.label());
    blocking(move || {
        Ok(WindowCapabilities {
            capabilities: window.state::<CaptureState>().capabilities(),
            capture_page_id,
        })
    })
    .await
}

#[tauri::command]
pub async fn capture_list_sources<R: Runtime>(
    app: AppHandle<R>,
) -> CaptureResult<Vec<CaptureSourceInfo>> {
    blocking(move || app.state::<CaptureState>().list_sources()).await
}

#[tauri::command]
pub async fn capture_snapshot<R: Runtime>(
    window: WebviewWindow<R>,
    request: SnapshotRequest,
) -> CaptureResult<CaptureSnapshotView> {
    let page = Page::new(window);
    blocking(move || {
        let window = &page.window;
        let desktop = window.state::<BackendState>();
        let _work = desktop.updates.begin_work()?;
        page.check()?;
        #[cfg(any(windows, target_os = "linux"))]
        let image = visibility::snapshot(&page, &request)?;
        #[cfg(not(any(windows, target_os = "linux")))]
        let image = window.state::<CaptureState>().capture_snapshot(&request)?;
        page.check()?;
        Ok(image)
    })
    .await
}

#[tauri::command]
pub async fn capture_thumbnail<R: Runtime>(
    window: WebviewWindow<R>,
    request: ThumbnailRequest,
) -> CaptureResult<CaptureThumbnailView> {
    let page = Page::new(window);
    blocking(move || {
        page.check()?;
        let thumbnail = page
            .window
            .state::<CaptureState>()
            .capture_thumbnail(&request)?;
        page.check()?;
        Ok(thumbnail)
    })
    .await
}

#[tauri::command]
pub async fn capture_video_start<R: Runtime>(
    window: WebviewWindow<R>,
    request: VideoStartRequest,
    capture_page_id: Option<String>,
) -> CaptureResult<VideoStatusView> {
    blocking(move || {
        let desktop = window.state::<BackendState>();
        let _work = desktop.updates.begin_work()?;
        let state = window.state::<CaptureState>();
        let current = || {
            capture_page_id
                .as_deref()
                .is_some_and(|id| state.current_page(window.label(), id))
        };
        if !current() {
            return Err(CaptureCommandError::new(
                "video_not_recording",
                "The capture page is no longer active.",
            ));
        }
        #[cfg(all(windows, feature = "windows-recording"))]
        let owner = super::windows_video::for_window(window.clone());
        #[cfg(not(all(windows, feature = "windows-recording")))]
        let owner = super::media::VideoOwner::default();
        let result = state.video_start_owned(window.label(), &request, owner, || {
            current() && window.is_visible().unwrap_or(false)
        });
        if result.is_err() {
            if let Some(id) = state.pending_video_discard(window.label()) {
                discard_recording(window.app_handle(), id);
            }
        }
        result
    })
    .await
}

// No UI remains to collect a slow shutdown. Keep one timer per abandoned
// session and release blocking threads between attempts, even if a driver
// never acknowledges shutdown. The same ID is checked under the control lock.
fn discard_recording<R: Runtime>(app: &AppHandle<R>, id: String) {
    if !app.state::<CaptureState>().schedule_video_cleanup(&id) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let delays = [0, 100, 400, 1_000, 2_000, 4_000].into_iter();
        for delay_ms in delays.chain(std::iter::repeat(10_000)) {
            if delay_ms > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
            }
            let handle = app.clone();
            let ticket = id.clone();
            let result = blocking(move || {
                handle
                    .state::<CaptureState>()
                    .discard_abandoned_video(&ticket)
            })
            .await;
            if result.is_ok() {
                break;
            }
            if delay_ms == 400 {
                tracing::warn!("Capture is still closing; desktop restart remains blocked");
            }
        }
    });
}

pub(crate) fn owner_destroyed<R: Runtime>(app: &AppHandle<R>, window: &str) {
    let Some(id) = app
        .try_state::<CaptureState>()
        .and_then(|state| state.video_owner_destroyed(window))
    else {
        return;
    };
    discard_recording(app, id);
}

#[tauri::command]
pub async fn capture_video_finished<R: Runtime>(
    window: WebviewWindow<R>,
    recording_id: String,
) -> CaptureResult<bool> {
    blocking(move || {
        window
            .state::<CaptureState>()
            .video_finished(window.label(), &recording_id)
    })
    .await
}

#[tauri::command]
pub async fn capture_video_stop<R: Runtime>(
    window: WebviewWindow<R>,
    recording_id: String,
) -> CaptureResult<CaptureVideoResultView> {
    blocking(move || {
        let desktop = window.state::<BackendState>();
        let _work = desktop.updates.begin_work()?;
        window
            .state::<CaptureState>()
            .video_stop(window.label(), &recording_id)
    })
    .await
}

#[tauri::command]
pub async fn capture_video_cancel<R: Runtime>(
    window: WebviewWindow<R>,
    recording_id: String,
    abandon: Option<bool>,
) -> CaptureResult<VideoStatusView> {
    blocking(move || {
        let state = window.state::<CaptureState>();
        let result = state.video_cancel(window.label(), &recording_id);
        if result.is_err() && abandon == Some(true) {
            if let Some(ticket) = state.abandon_video(window.label(), Some(&recording_id)) {
                discard_recording(window.app_handle(), ticket);
            }
        }
        result
    })
    .await
}

// Queue before entering the blocking pool: its workers can otherwise run a
// pending opt-in after a later unregister. Status takes the same manager lock.
async fn hotkey<R: Runtime>(
    window: WebviewWindow<R>,
    work: impl FnOnce(&Page<R>, &CaptureState) -> CaptureResult<HotkeyStatus> + Send + 'static,
) -> CaptureResult<HotkeyStatus> {
    let page = Page::new(window);
    let queue = page.window.state::<PendingCommands>().hotkeys.clone();
    let turn = queue.lock_owned().await;
    blocking(move || {
        let _turn = turn;
        work(&page, &page.window.state::<CaptureState>())
    })
    .await
}

#[tauri::command]
pub async fn capture_hotkey_status<R: Runtime>(
    window: WebviewWindow<R>,
) -> CaptureResult<HotkeyStatus> {
    hotkey(window, |_, state| Ok(state.hotkey_status())).await
}

#[tauri::command]
pub async fn capture_hotkey_register<R: Runtime>(
    window: WebviewWindow<R>,
    accelerator: String,
) -> CaptureResult<HotkeyStatus> {
    hotkey(window, move |page, state| {
        page.check()?;
        let status = state.hotkey_register(&accelerator)?;
        if let Err(stale) = page.check() {
            state.hotkey_unregister()?;
            return Err(stale);
        }
        Ok(status)
    })
    .await
}

#[tauri::command]
pub async fn capture_hotkey_unregister<R: Runtime>(
    window: WebviewWindow<R>,
) -> CaptureResult<HotkeyStatus> {
    hotkey(window, |_, state| state.hotkey_unregister()).await
}

#[tauri::command(async)]
pub fn capture_draft_save<R: Runtime>(
    window: WebviewWindow<R>,
    state: State<'_, CaptureState>,
    desktop: State<'_, BackendState>,
    owner: AccountScope,
    draft: Value,
    expected_revision: Option<String>,
) -> CaptureResult<DraftSummaryView> {
    let _work = desktop.updates.begin_work()?;
    state.account_drafts(&desktop, &owner)?.save_revision(
        window.label(),
        draft,
        expected_revision.as_deref(),
    )
}

#[tauri::command(async)]
pub fn capture_draft_load(
    state: State<'_, CaptureState>,
    desktop: State<'_, BackendState>,
    owner: AccountScope,
    draft_id: String,
) -> CaptureResult<Option<SavedDraftView>> {
    let result = state
        .account_drafts(&desktop, &owner)?
        .load_revision(&draft_id)?;
    desktop.authorize_account(&owner)?;
    Ok(result)
}

#[tauri::command(async)]
pub fn capture_draft_list(
    state: State<'_, CaptureState>,
    desktop: State<'_, BackendState>,
    owner: AccountScope,
) -> CaptureResult<Vec<DraftSummaryView>> {
    let result = state.account_drafts(&desktop, &owner)?.list_drafts()?;
    desktop.authorize_account(&owner)?;
    Ok(result)
}

#[tauri::command(async)]
pub fn capture_draft_study(
    state: State<'_, CaptureState>,
    desktop: State<'_, BackendState>,
    owner: AccountScope,
    draft_id: String,
    capture_id: String,
    expected_revision: String,
    operation: StudyOperation,
) -> CaptureResult<StudyRequestView> {
    let _work = desktop.updates.begin_work()?;
    let request = state.account_drafts(&desktop, &owner)?.study_request(
        &draft_id,
        &capture_id,
        &expected_revision,
        operation,
        super::unix_ms_now(),
    )?;
    desktop.authorize_account(&owner)?;
    Ok(request)
}

#[tauri::command(async)]
pub fn capture_draft_delete<R: Runtime>(
    window: WebviewWindow<R>,
    state: State<'_, CaptureState>,
    desktop: State<'_, BackendState>,
    owner: AccountScope,
    draft_id: String,
    expected_revision: Option<String>,
) -> CaptureResult<()> {
    let _work = desktop.updates.begin_work()?;
    state.account_drafts(&desktop, &owner)?.delete_draft(
        window.label(),
        &draft_id,
        expected_revision.as_deref(),
    )
}

#[tauri::command]
pub async fn capture_upload<R: Runtime>(
    window: WebviewWindow<R>,
    capture: State<'_, CaptureState>,
    state: State<'_, BackendState>,
    owner: AccountScope,
    draft_id: String,
    expected_revision: String,
    request: UploadRequest,
) -> CaptureResult<Value> {
    let _work = state.updates.begin_work()?;
    let store = capture.account_drafts(&state, &owner)?;
    let envelope = upload::build_upload_envelope(&request)?;
    let mut reservation = store.begin_upload(
        window.label(),
        &draft_id,
        &expected_revision,
        &request,
        &envelope,
    )?;
    drop(request);
    let upload = upload::send_upload(Some(window.app_handle()), &state, &owner, envelope).await?;
    reservation.confirm(upload.receipt);
    Ok(upload.body)
}

#[tauri::command]
pub async fn capture_conversation(
    app: AppHandle,
    state: State<'_, BackendState>,
    owner: AccountScope,
    project_id: String,
    capture_id: String,
    request: Option<Value>,
) -> CaptureResult<Value> {
    let _work = state.updates.begin_work()?;
    upload::conversation(
        Some(&app),
        &state,
        &owner,
        &project_id,
        &capture_id,
        request.as_ref(),
    )
    .await
}

#[tauri::command]
pub async fn capture_intake_create_task(
    app: AppHandle,
    state: State<'_, BackendState>,
    owner: AccountScope,
    capture_id: String,
    idempotency_key: String,
    request: Value,
) -> CaptureResult<Value> {
    let _work = state.updates.begin_work()?;
    upload::perform_create_task(
        Some(&app),
        &state,
        &owner,
        &capture_id,
        &idempotency_key,
        &request,
    )
    .await
}

#[tauri::command]
pub async fn capture_intake_attach(
    app: AppHandle,
    state: State<'_, BackendState>,
    owner: AccountScope,
    capture_id: String,
    idempotency_key: String,
    request: Value,
) -> CaptureResult<Value> {
    let _work = state.updates.begin_work()?;
    upload::perform_attach_capture(
        Some(&app),
        &state,
        &owner,
        &capture_id,
        &idempotency_key,
        &request,
    )
    .await
}
