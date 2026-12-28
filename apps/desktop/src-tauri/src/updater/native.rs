//! Native ownership of update offers and restart coordination across hidden and visible windows.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime, State, WebviewWindow};
use tauri_plugin_updater::UpdaterExt;
use tokio::sync::{Mutex as AsyncMutex, Notify, RwLock, RwLockReadGuard, RwLockWriteGuard};
use uuid::Uuid;

use super::{
    source::Source, updater_status_from_raw, ChannelManifest, DesktopTarget, UpdateChannel,
    UpdateRejection as Reject, UpdaterStatus,
};
use crate::{api::ApiErrorPayload, capture::CaptureState, BackendState};

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod linux;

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
            // Authentication requires exactly one entry for the compiled target.
            size_bytes: self
                .manifest
                .platforms
                .values()
                .next()
                .expect("authenticated platform")
                .size_bytes,
        }
    }
}

#[derive(Clone, Serialize)]
pub(crate) struct InstallResult {
    offer_id: String,
    request_id: Option<String>,
    code: &'static str,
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
    // At most one receipt per window. Polling must never contend for the install lock.
    finished: Mutex<BTreeMap<String, InstallResult>>,
    windows: Mutex<Option<WindowCheck>>,
    changed: Notify,
    writes: RwLock<()>,
}

impl Coordinator {
    fn finish(&self, offer: Offer, reason: Reject, request_id: Option<String>) {
        if let Ok(mut finished) = self.finished.lock() {
            finished.insert(
                offer.window,
                InstallResult {
                    offer_id: offer.id,
                    request_id,
                    code: reason.code(),
                },
            );
        }
    }

    fn accept(&self, slot: &mut Option<Offer>, window: &str, id: &str) -> Result<Offer, Reject> {
        // Only consuming a native offer can publish a result. A busy, forged or
        // replayed invocation cannot end or overwrite another attempt.
        let offer = slot
            .take_if(|grant| grant.id == id && grant.window == window)
            .ok_or(Reject::Expired)?;
        if offer.created.elapsed() >= OFFER_TTL {
            self.finish(offer, Reject::Expired, None);
            return Err(Reject::Expired);
        }
        Ok(offer)
    }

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
        DesktopTarget::current()?,
    )?;
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    linux::installed_path().map_err(|_| Reject::Unconfigured)?;
    Ok(source)
}

pub(super) fn status<R: Runtime>(app: &AppHandle<R>) -> UpdaterStatus {
    let mut status = updater_status_from_raw(raw_config(app));
    match &app.state::<Channel>().0 {
        Ok(source) => status.check_on_startup = source.target == DesktopTarget::LinuxElf,
        Err(_) => {
            status.configured = false;
            status.status = "updater_not_configured";
        }
    }
    status
}

#[tauri::command]
pub(crate) async fn updater_check<R: Runtime>(
    app: AppHandle<R>,
    window: WebviewWindow<R>,
    state: State<'_, BackendState>,
    startup: Option<bool>,
) -> Result<Check, ApiErrorPayload> {
    let mut slot = state.updates.offer.try_lock().map_err(|_| Reject::Busy)?;
    let mut status = self::status(&app);
    if startup == Some(true)
        && (slot.is_some() || !status.check_on_startup || window.label() != "hub")
    {
        // Discovery must never replace a manual offer in this or another window.
        return Err(Reject::Busy.into());
    }
    if let Some(replaced) = slot.take() {
        state.updates.finish(replaced, Reject::Expired, None);
    }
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
pub(crate) fn updater_install_result<R: Runtime>(
    window: WebviewWindow<R>,
    state: State<'_, BackendState>,
    offer_id: String,
) -> Option<InstallResult> {
    state
        .updates
        .finished
        .lock()
        .ok()?
        .get(window.label())
        .filter(|result| result.offer_id == offer_id)
        .cloned()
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
    let offer = coordinator.accept(&mut slot, window.label(), &offer_id)?;
    // Keep the freeze until the outcome is readable, even if the command reply
    // is lost. A successful handoff exits or replaces this process.
    let mut preparation = None;
    let result = install(&app, &state, &capture, &offer, &mut preparation).await;
    let request_id = preparation.as_ref().map(|request| request.id.clone());
    coordinator.finish(
        offer,
        result.err().unwrap_or(Reject::InstallFailed),
        request_id.clone(),
    );
    result.map_err(|reason| ApiErrorPayload {
        request_id,
        ..reason.into()
    })
}

async fn install<'a, R: Runtime>(
    app: &'a AppHandle<R>,
    state: &'a BackendState,
    capture: &CaptureState,
    offer: &Offer,
    preparation: &mut Option<Preparation<'a, R>>,
) -> Result<(), Reject> {
    let coordinator = &state.updates;
    if capture.recording() || state.is_exit_requested() {
        return Err(Reject::WorkPending);
    }
    let channel = app.state::<Channel>();
    let source = channel.0.as_ref().map_err(|reason| *reason)?;
    // Restore only the native, previously authenticated manifest. Never fetch
    // "latest" again between showing the notes and installing the selected bytes.
    let on_exit = app.clone();
    let updater = app
        .updater_builder()
        .target(source.target.key())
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
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    update
        .verify(&bytes)
        .map_err(|_| Reject::SignatureInvalid)?;
    *preparation = Some(Preparation::start(app, coordinator)?);
    tokio::time::timeout(READY_TIMEOUT, coordinator.wait_until_ready())
        .await
        .map_err(|_| Reject::WorkPending)??;
    // Even the candidate's --version probe waits for every window's consent.
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    let staged = {
        let manifest = offer.manifest.clone();
        tauri::async_runtime::spawn_blocking(move || linux::stage(&bytes, &manifest))
            .await
            .map_err(|_| Reject::InstallFailed)??
    };
    // Recheck the window inventory and the native recording state at hand-off.
    let current = labels(app);
    let ready = coordinator
        .windows
        .lock()
        .map_err(|_| Reject::WorkPending)?
        .as_ref()
        .is_some_and(|check| check.windows == current && check.complete() == Ok(true));
    if !ready || capture.recording() || state.is_exit_requested() {
        return Err(Reject::WorkPending);
    }
    if offer.created.elapsed() >= OFFER_TTL {
        return Err(Reject::Expired);
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        staged.restart()
    }
    #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
    {
        // The plugin verifies the signature again before handing the bytes to NSIS.
        if update.install(bytes).is_err() {
            state.set_update_exit(false);
            return Err(Reject::InstallFailed);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
