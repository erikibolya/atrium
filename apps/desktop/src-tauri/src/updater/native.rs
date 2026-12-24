//! Native ownership of update offers and restart coordination across hidden and visible windows.
use std::collections::BTreeSet;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime, State, WebviewWindow};
use tauri_plugin_updater::UpdaterExt;
use tokio::sync::{Mutex as AsyncMutex, Notify, RwLock, RwLockReadGuard, RwLockWriteGuard};
use uuid::Uuid;

use super::{
    source::Source, updater_status_from_raw, ChannelManifest, UpdateChannel,
    UpdateRejection as Reject, UpdaterStatus, PLATFORM_WINDOWS_NSIS,
};
use crate::{api::ApiErrorPayload, capture::CaptureState, BackendState};

const OFFER_TTL: Duration = Duration::from_secs(10 * 60);
const READY_TIMEOUT: Duration = Duration::from_secs(6);

impl From<Reject> for ApiErrorPayload {
    fn from(reason: Reject) -> Self {
        Self::new(reason.code(), "The desktop update could not be completed.")
    }
}

#[derive(Serialize)]
pub(crate) struct Check {
    #[serde(flatten)]
    status: UpdaterStatus,
    offer: Option<OfferView>,
}

#[derive(Serialize)]
struct OfferView {
    id: String,
    version: String,
    notes: String,
    size_bytes: u64,
}

struct Offer {
    id: String,
    window: String,
    created: Instant,
    manifest: ChannelManifest,
}

impl Offer {
    fn new(window: &str, manifest: ChannelManifest) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            window: window.to_owned(),
            created: Instant::now(),
            manifest,
        }
    }

    fn view(&self) -> OfferView {
        OfferView {
            id: self.id.clone(),
            version: self.manifest.version.clone(),
            notes: self.manifest.notes.clone(),
            size_bytes: self.manifest.platforms[PLATFORM_WINDOWS_NSIS].size_bytes,
        }
    }

    fn accept(slot: &mut Option<Self>, window: &str, id: &str) -> Result<Self, Reject> {
        slot.take_if(|grant| grant.id == id && grant.window == window)
            .filter(|grant| grant.created.elapsed() < OFFER_TTL)
            .ok_or(Reject::Expired)
    }
}

struct WindowCheck {
    id: String,
    windows: BTreeSet<String>,
    ready: BTreeSet<String>,
    veto: bool,
}

impl WindowCheck {
    fn respond(&mut self, window: &str, request_id: &str, ready: bool) -> Result<(), Reject> {
        if self.id != request_id || !self.windows.contains(window) {
            return Err(Reject::Expired);
        }
        // A veto is final, even if a stale "ready" IPC arrives later.
        self.veto |= !ready;
        self.ready.insert(window.to_owned());
        Ok(())
    }

    fn complete(&self) -> Result<bool, Reject> {
        if self.veto || self.windows.is_empty() {
            return Err(Reject::WorkPending);
        }
        Ok(self.ready == self.windows)
    }
}

#[derive(Default)]
pub(crate) struct Coordinator {
    // Holding this lock across the operation serializes checks and installs.
    // No requests queue behind an install; each must start with a fresh check.
    offer: AsyncMutex<Option<Offer>>,
    windows: Mutex<Option<WindowCheck>>,
    changed: Notify,
    writes: RwLock<()>,
}

impl Coordinator {
    pub(crate) fn begin_work(&self) -> Result<RwLockReadGuard<'_, ()>, ApiErrorPayload> {
        self.writes.try_read().map_err(|_| Reject::Busy.into())
    }

    fn respond(&self, window: &str, request_id: &str, ready: bool) -> Result<(), Reject> {
        self.windows
            .lock()
            .map_err(|_| Reject::WorkPending)?
            .as_mut()
            .ok_or(Reject::Expired)?
            .respond(window, request_id, ready)?;
        self.changed.notify_one();
        Ok(())
    }

    async fn wait_until_ready(&self) -> Result<(), Reject> {
        loop {
            let notified = self.changed.notified();
            if self
                .windows
                .lock()
                .map_err(|_| Reject::WorkPending)?
                .as_ref()
                .ok_or(Reject::WorkPending)?
                .complete()?
            {
                return Ok(());
            }
            notified.await;
        }
    }
}

fn labels<R: Runtime>(app: &AppHandle<R>) -> BTreeSet<String> {
    app.webview_windows().into_keys().collect()
}

struct Preparation<'a, R: Runtime> {
    app: &'a AppHandle<R>,
    coordinator: &'a Coordinator,
    id: String,
    _exclusive: RwLockWriteGuard<'a, ()>,
}

impl<'a, R: Runtime> Preparation<'a, R> {
    fn start(app: &'a AppHandle<R>, coordinator: &'a Coordinator) -> Result<Self, Reject> {
        // Freeze writers before taking the snapshot. Otherwise a capture could
        // finish after its window acknowledged but before the last window did.
        let exclusive = coordinator
            .writes
            .try_write()
            .map_err(|_| Reject::WorkPending)?;
        let id = Uuid::new_v4().to_string();
        let windows = labels(app);
        *coordinator
            .windows
            .lock()
            .map_err(|_| Reject::WorkPending)? = Some(WindowCheck {
            id: id.clone(),
            windows,
            ready: BTreeSet::new(),
            veto: false,
        });
        let preparation = Self {
            app,
            coordinator,
            id,
            _exclusive: exclusive,
        };
        app.emit("atrium://prepare-update", &preparation.id)
            .map_err(|_| Reject::WorkPending)?;
        Ok(preparation)
    }
}

impl<R: Runtime> Drop for Preparation<'_, R> {
    fn drop(&mut self) {
        if let Ok(mut windows) = self.coordinator.windows.lock() {
            *windows = None;
        }
        let _ = self.app.emit("atrium://finish-update", &self.id);
    }
}

fn raw_config<R: Runtime>(app: &AppHandle<R>) -> &serde_json::Value {
    app.config()
        .plugins
        .0
        .get("updater")
        .unwrap_or(&serde_json::Value::Null)
}

/// Trusted native state, constructed once using only the compiled configuration.
pub(super) struct Channel(pub(super) Result<Source, Reject>);

pub(crate) fn configure(app: &AppHandle) {
    app.manage(Channel(source(app)));
}

fn source(app: &AppHandle) -> Result<Source, Reject> {
    let channel = UpdateChannel::parse(crate::version::build_channel().as_str())
        .ok_or(Reject::ChannelNotAllowed)?;
    let source = Source::from_config(
        raw_config(app),
        channel,
        option_env!("ATRIUM_UPDATER_ARTIFACT_BASE_URL"),
    )?;
    if !cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        return Err(Reject::UnknownPlatform);
    }
    Ok(source)
}

pub(super) fn status<R: Runtime>(app: &AppHandle<R>) -> UpdaterStatus {
    let mut status = updater_status_from_raw(raw_config(app));
    if app.state::<Channel>().0.is_err() {
        status.configured = false;
        status.status = "updater_not_configured";
    }
    status
}

#[tauri::command]
pub(crate) async fn updater_check<R: Runtime>(
    app: AppHandle<R>,
    window: WebviewWindow<R>,
    state: State<'_, BackendState>,
) -> Result<Check, ApiErrorPayload> {
    let mut slot = state.updates.offer.try_lock().map_err(|_| Reject::Busy)?;
    *slot = None;
    let mut status = updater_status_from_raw(raw_config(&app));
    let channel = app.state::<Channel>();
    let source = match &channel.0 {
        Ok(source) => source,
        Err(Reject::Unconfigured) => {
            return Ok(Check {
                status: self::status(&app),
                offer: None,
            })
        }
        Err(reason) => return Err((*reason).into()),
    };
    let manifest = source.check(status.current_version).await?;
    *slot = manifest.map(|manifest| Offer::new(window.label(), manifest));
    status.status = if slot.is_some() {
        "update_available"
    } else {
        "updater_current"
    };
    Ok(Check {
        status,
        offer: slot.as_ref().map(Offer::view),
    })
}

#[tauri::command]
pub(crate) fn updater_ready<R: Runtime>(
    window: WebviewWindow<R>,
    state: State<'_, BackendState>,
    request_id: String,
    ready: bool,
) -> Result<(), ApiErrorPayload> {
    state
        .updates
        .respond(window.label(), &request_id, ready)
        .map_err(Into::into)
}

#[tauri::command]
pub(crate) async fn updater_install<R: Runtime>(
    app: AppHandle<R>,
    window: WebviewWindow<R>,
    state: State<'_, BackendState>,
    capture: State<'_, CaptureState>,
    offer_id: String,
) -> Result<(), ApiErrorPayload> {
    let coordinator = &state.updates;
    let mut slot = coordinator.offer.try_lock().map_err(|_| Reject::Busy)?;
    let offer = Offer::accept(&mut slot, window.label(), &offer_id)?;
    if capture.recording() || state.is_exit_requested() {
        return Err(Reject::WorkPending.into());
    }
    let channel = app.state::<Channel>();
    let source = channel.0.as_ref().map_err(|reason| *reason)?;
    // Restore only the native, previously authenticated manifest. Never fetch
    // "latest" again between showing the notes and installing the selected bytes.
    let on_exit = app.clone();
    let updater = app
        .updater_builder()
        .target(PLATFORM_WINDOWS_NSIS)
        .restart_after_install(true)
        .on_before_exit(move || {
            // Tauri invokes this *before* ShellExecuteW. Leave windows and tray
            // intact in case Windows refuses to launch the installer.
            on_exit.state::<BackendState>().set_update_exit(true);
        })
        .build()
        .map_err(|_| Reject::Unconfigured)?;
    let update = updater
        .restore_update(serde_json::to_value(&offer.manifest).map_err(|_| Reject::ManifestInvalid)?)
        .map_err(|_| Reject::ManifestInvalid)?
        .ok_or(Reject::NotNewer)?;
    let bytes = source.download(&offer.manifest).await?;
    let _preparation = Preparation::start(&app, coordinator)?;
    tokio::time::timeout(READY_TIMEOUT, coordinator.wait_until_ready())
        .await
        .map_err(|_| Reject::WorkPending)??;
    // Recheck the window inventory and the native recording state at hand-off.
    let current = labels(&app);
    let ready = coordinator
        .windows
        .lock()
        .map_err(|_| Reject::WorkPending)?
        .as_ref()
        .is_some_and(|check| check.windows == current && check.complete() == Ok(true));
    if !ready || capture.recording() || state.is_exit_requested() {
        return Err(Reject::WorkPending.into());
    }
    if offer.created.elapsed() >= OFFER_TTL {
        return Err(Reject::Expired.into());
    }
    // The pinned plugin verifies the version and signature again before handing
    // the bytes to NSIS. Windows exits the process only on a successful launch.
    if update.install(bytes).is_err() {
        state.set_update_exit(false);
        return Err(Reject::InstallFailed.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests;
