//! Thin Tauri command wrappers over [`CaptureState`] and authenticated upload helpers.
//!
//! Registration snippet for `apps/desktop/src-tauri/src/lib.rs`:
//! - `pub mod capture;`
//! - `app.manage(capture::CaptureState::new(app_data_dir));` in `setup`
//! - add the `capture_*` commands below to `tauri::generate_handler![...]`.
//!
//! Capabilities stay `core:default` only: custom app commands do not need plugin permissions.

use serde_json::Value;
use tauri::{AppHandle, Manager, Runtime, State, WebviewWindow};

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

// Keep GTK and the async executor responsive while waiting for portal
// consent, a frame or the WebM trailer.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> CaptureResult<T> + Send + 'static,
) -> CaptureResult<T> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|_| CaptureCommandError::new("capture_failed", "Capture failed."))?
}

#[tauri::command]
pub async fn capture_capabilities<R: Runtime>(
    app: AppHandle<R>,
) -> CaptureResult<CaptureCapabilities> {
    blocking(move || Ok(app.state::<CaptureState>().capabilities())).await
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
    #[cfg(target_os = "linux")]
    let restore = window.clone();
    let result = blocking(move || {
        let desktop = window.state::<BackendState>();
        let _work = desktop.updates.begin_work()?;
        let state = window.state::<CaptureState>();
        #[cfg(target_os = "linux")]
        {
            super::media::validate_snapshot_request(&request)?;
            // Keep the requesting Capture window out of the selected screen.
            window.hide().map_err(|_| {
                CaptureCommandError::new("capture_failed", "Could not hide Capture.")
            })?;
        }
        state.capture_snapshot(&request)
    })
    .await;
    #[cfg(target_os = "linux")]
    {
        let _ = restore.show();
        let _ = restore.set_focus();
    }
    result
}

#[tauri::command]
pub fn capture_thumbnail(
    state: State<'_, CaptureState>,
    request: ThumbnailRequest,
) -> CaptureResult<CaptureThumbnailView> {
    state.capture_thumbnail(&request)
}

#[tauri::command]
pub async fn capture_video_start<R: Runtime>(
    window: WebviewWindow<R>,
    request: VideoStartRequest,
) -> CaptureResult<VideoStatusView> {
    blocking(move || {
        let desktop = window.state::<BackendState>();
        let _work = desktop.updates.begin_work()?;
        window
            .state::<CaptureState>()
            .video_start(window.label(), &request)
    })
    .await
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
) -> CaptureResult<VideoStatusView> {
    blocking(move || {
        window
            .state::<CaptureState>()
            .video_cancel(window.label(), &recording_id)
    })
    .await
}

#[tauri::command]
pub fn capture_hotkey_status(state: State<'_, CaptureState>) -> HotkeyStatus {
    state.hotkey_status()
}

#[tauri::command]
pub fn capture_hotkey_register(
    state: State<'_, CaptureState>,
    accelerator: String,
) -> CaptureResult<HotkeyStatus> {
    state.hotkey_register(&accelerator)
}

#[tauri::command]
pub fn capture_hotkey_unregister(state: State<'_, CaptureState>) -> CaptureResult<HotkeyStatus> {
    state.hotkey_unregister()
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
