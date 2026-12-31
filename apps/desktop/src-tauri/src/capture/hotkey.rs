//! Global hotkey validation and registration state (Windows first, fail-closed elsewhere).
//!
//! On Windows [`SystemHotkeyRegistrar`] uses the native `RegisterHotKey` backend on a dedicated
//! message-pump thread; on other platforms it fails closed with `hotkey_unavailable`. The manager
//! keeps conflict-safe registration/unregistration state behind an injectable
//! [`HotkeyRegistrar`] trait so tests and platform backends can exercise it without modifying
//! host configuration.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::error::{CaptureCommandError, CaptureResult};

/// Suggested accelerator only. Registration requires explicit session opt-in.
pub const DEFAULT_SCREENSHOT_HOTKEY: &str = "Ctrl+Shift+4";

/// Opaque per-registration identity. A queued press retains the allocation, so
/// even unregistering and re-registering the same chord cannot revive it.
#[derive(Clone, Default)]
pub struct Registration(Arc<RegistrationState>);

#[derive(Default)]
struct RegistrationState {
    queued: AtomicBool,
    revoked: AtomicBool,
}

impl Registration {
    fn revoke(&self) {
        self.0.revoked.store(true, Ordering::Release);
    }
}

pub struct Press {
    registration: Registration,
    queued: Instant,
}

impl Drop for Press {
    fn drop(&mut self) {
        self.registration.0.queued.store(false, Ordering::Release);
    }
}

const MAX_AGE: Duration = Duration::from_secs(1);

#[cfg(any(windows, test))]
pub(super) struct Binding {
    id: i32,
    chord: u32,
    registration: Registration,
}

#[cfg(any(windows, test))]
impl Binding {
    pub fn new(id: i32, modifiers: u32, vk: u32, registration: Registration) -> Self {
        Self {
            id,
            chord: (vk << 16) | modifiers,
            registration,
        }
    }

    pub fn dispatch(
        &self,
        id: usize,
        chord: isize,
        age_ms: u32,
        handler: impl FnOnce(&Registration),
    ) {
        if i32::try_from(id) == Ok(self.id)
            && u32::try_from(chord) == Ok(self.chord)
            && Duration::from_millis(age_ms.into()) <= MAX_AGE
            && !self.registration.0.revoked.load(Ordering::Acquire)
        {
            handler(&self.registration);
        }
    }
}

/// Serializable hotkey registration status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotkeyStatus {
    /// Whether a native registration backend is available.
    pub supported: bool,
    /// Currently registered accelerator (canonical form).
    pub accelerator: Option<String>,
    /// Backend name (`unavailable`, `fake`, `windows`, ...).
    pub backend: String,
    /// `hotkey_release_pending` means callbacks are revoked but cleanup is unconfirmed.
    pub error: Option<String>,
}

/// Injectable registrar for global hotkeys.
pub trait HotkeyRegistrar: Send + Sync {
    fn backend_name(&self) -> &str;
    fn supported(&self) -> bool {
        true
    }
    fn register(&self, accelerator: &str) -> CaptureResult<()>;
    fn register_bound(&self, accelerator: &str, _: Registration) -> CaptureResult<()> {
        self.register(accelerator)
    }
    fn unregister(&self, accelerator: &str) -> CaptureResult<()>;
}

/// Default fail-closed registrar: no OS hotkey is registered in this build.
pub struct UnavailableHotkeyRegistrar;

impl UnavailableHotkeyRegistrar {
    /// Creates the fail-closed registrar.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl Default for UnavailableHotkeyRegistrar {
    fn default() -> Self {
        Self
    }
}

impl HotkeyRegistrar for UnavailableHotkeyRegistrar {
    fn backend_name(&self) -> &str {
        "unavailable"
    }

    fn supported(&self) -> bool {
        false
    }

    fn register(&self, _accelerator: &str) -> CaptureResult<()> {
        Err(CaptureCommandError::new(
            "hotkey_unavailable",
            "Global hotkey registration is unavailable on this build.",
        ))
    }

    fn unregister(&self, _accelerator: &str) -> CaptureResult<()> {
        Ok(())
    }
}

/// Production hotkey registrar: Windows `RegisterHotKey` backend, fail-closed elsewhere.
#[cfg(windows)]
pub type SystemHotkeyRegistrar = super::windows::WindowsHotkeyRegistrar;

/// Production hotkey registrar: Windows `RegisterHotKey` backend, fail-closed elsewhere.
#[cfg(not(windows))]
pub type SystemHotkeyRegistrar = UnavailableHotkeyRegistrar;

/// Validates and canonicalizes an accelerator string (e.g. `Ctrl+Shift+4`).
///
/// The accelerator must be bounded, free of control characters, use known modifiers and end in
/// an allowlisted key. Bare keys require PrintScreen or a function key so capture cannot be
/// bound to a normal typing key.
pub fn validate_hotkey(accelerator: &str) -> CaptureResult<String> {
    if accelerator.chars().any(char::is_control) {
        return Err(CaptureCommandError::new(
            "invalid_hotkey",
            "Hotkey must be a bounded accelerator string.",
        ));
    }
    let raw = accelerator.trim();
    if raw.is_empty() || raw.len() > 64 {
        return Err(CaptureCommandError::new(
            "invalid_hotkey",
            "Hotkey must be a bounded accelerator string.",
        ));
    }
    let mut parts = raw.split('+').map(str::trim).collect::<Vec<_>>();
    if parts.iter().any(|part| part.is_empty()) {
        return Err(CaptureCommandError::new(
            "invalid_hotkey",
            "Hotkey contains an empty token.",
        ));
    }
    let key_raw = parts.pop().unwrap_or_default();
    let mut modifiers: Vec<&'static str> = Vec::new();
    for modifier in parts {
        let canonical = match modifier.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => "Ctrl",
            "alt" => "Alt",
            "shift" => "Shift",
            "super" | "meta" | "win" => "Super",
            _ => {
                return Err(CaptureCommandError::new(
                    "invalid_hotkey",
                    "Hotkey contains an unknown modifier.",
                ));
            }
        };
        if modifiers.contains(&canonical) {
            return Err(CaptureCommandError::new(
                "invalid_hotkey",
                "Hotkey contains a duplicate modifier.",
            ));
        }
        modifiers.push(canonical);
    }
    let key = canonical_key(key_raw)?;
    let bare_allowed = key == "PrintScreen" || (key.starts_with('F') && key != "F");
    if modifiers.is_empty() && !bare_allowed {
        return Err(CaptureCommandError::new(
            "invalid_hotkey",
            "Hotkey needs a modifier for typing keys.",
        ));
    }
    let mut output: Vec<String> = modifiers.iter().map(|item| (*item).to_string()).collect();
    output.push(key);
    Ok(output.join("+"))
}

fn canonical_key(raw: &str) -> CaptureResult<String> {
    if raw.chars().count() == 1 {
        let ch = raw.chars().next().unwrap_or_default();
        if ch.is_ascii_alphanumeric() {
            return Ok(ch.to_ascii_uppercase().to_string());
        }
        return Err(CaptureCommandError::new(
            "invalid_hotkey",
            "Unsupported hotkey key.",
        ));
    }
    let lower = raw.to_ascii_lowercase();
    let named = match lower.as_str() {
        "printscreen" | "prtsc" => "PrintScreen",
        "space" => "Space",
        "insert" | "ins" => "Insert",
        "home" => "Home",
        "delete" | "del" => "Delete",
        "end" => "End",
        "pageup" | "pgup" => "PageUp",
        "pagedown" | "pgdn" => "PageDown",
        "escape" | "esc" => "Escape",
        "tab" => "Tab",
        "f1" => "F1",
        "f2" => "F2",
        "f3" => "F3",
        "f4" => "F4",
        "f5" => "F5",
        "f6" => "F6",
        "f7" => "F7",
        "f8" => "F8",
        "f9" => "F9",
        "f10" => "F10",
        "f11" => "F11",
        "f12" => "F12",
        _ => {
            return Err(CaptureCommandError::new(
                "invalid_hotkey",
                "Unsupported hotkey key.",
            ));
        }
    };
    Ok(named.to_string())
}

struct ManagerState {
    // A worker may still own this chord after a lost reply. Only a
    // confirmed registration may appear in status or deliver presses.
    reserved: Option<String>,
    registration: Option<Registration>,
    last_error: Option<String>,
}

/// Conflict-safe registration manager over an injectable registrar.
pub struct HotkeyManager {
    registrar: Arc<dyn HotkeyRegistrar>,
    closed: AtomicBool,
    state: Mutex<ManagerState>,
}

impl HotkeyManager {
    #[must_use]
    pub fn new(registrar: Arc<dyn HotkeyRegistrar>) -> Self {
        Self {
            registrar,
            closed: AtomicBool::new(false),
            state: Mutex::new(ManagerState {
                reserved: None,
                registration: None,
                last_error: None,
            }),
        }
    }

    /// Revoke immediately. Serialize cleanup behind any pending register, even
    /// if its reply is lost. Give the pump a short grace period before process
    /// exit without waiting on the manager lock or a full IPC timeout on UI.
    pub(crate) fn shutdown(self: &Arc<Self>) {
        if self.closed.swap(true, Ordering::AcqRel)
            || self.state.try_lock().is_ok_and(|s| s.reserved.is_none())
        {
            return;
        }
        let manager = self.clone();
        let (done, reply) = std::sync::mpsc::channel();
        if std::thread::Builder::new()
            .name("atrium-hotkey-exit".into())
            .spawn(move || {
                let _ = manager.unregister();
                let _ = done.send(());
            })
            .is_ok()
        {
            let _ = reply.recv_timeout(Duration::from_millis(200));
        }
    }

    fn ensure_open(&self) -> CaptureResult<()> {
        if self.closed.load(Ordering::Acquire) {
            return Err(CaptureCommandError::new(
                "hotkey_unavailable",
                "The application is exiting.",
            ));
        }
        Ok(())
    }

    #[must_use]
    pub fn status(&self) -> HotkeyStatus {
        let guard = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.status_unlocked(&guard)
    }

    // Neither the message pump nor the UI can wait for an IPC command which
    // itself needs the pump to acknowledge registration.
    fn current(&self, registration: &Registration) -> bool {
        self.state.try_lock().is_ok_and(|state| {
            !self.closed.load(Ordering::Acquire)
                && state
                    .registration
                    .as_ref()
                    .is_some_and(|r| Arc::ptr_eq(&r.0, &registration.0))
        })
    }

    pub fn press(&self, registration: &Registration) -> Option<Press> {
        if !self.current(registration) || registration.0.queued.swap(true, Ordering::AcqRel) {
            return None;
        }
        Some(Press {
            registration: registration.clone(),
            queued: Instant::now(),
        })
    }

    pub fn accepts(&self, press: &Press) -> bool {
        press.queued.elapsed() <= MAX_AGE && self.current(&press.registration)
    }

    /// Registers a validated accelerator, unregistering a previous different one first.
    pub fn register(&self, accelerator: &str) -> CaptureResult<HotkeyStatus> {
        let canonical = validate_hotkey(accelerator)?;
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.ensure_open()?;
        if guard.registration.is_some() && guard.reserved.as_deref() == Some(canonical.as_str()) {
            guard.last_error = None;
            return Ok(self.status_unlocked(&guard));
        }
        if !self.registrar.supported() {
            let error = CaptureCommandError::new(
                "hotkey_unavailable",
                "Global hotkey registration is unavailable on this build.",
            );
            guard.last_error = Some(error.code.clone());
            return Err(error);
        }
        self.release(&mut guard)?;
        self.ensure_open()?;
        let registration = Registration::default();
        match self
            .registrar
            .register_bound(&canonical, registration.clone())
        {
            Ok(()) => {
                guard.reserved = Some(canonical);
                if let Err(error) = self.ensure_open() {
                    registration.revoke();
                    return Err(error);
                }
                guard.registration = Some(registration);
                guard.last_error = None;
                Ok(self.status_unlocked(&guard))
            }
            Err(error) => {
                registration.revoke();
                // A conflict definitively belongs to someone else. Otherwise
                // require an ordered, idempotent cleanup before any retry.
                if error.code != "hotkey_conflict" {
                    guard.reserved = Some(canonical);
                }
                guard.last_error = Some(error.code.clone());
                Err(error)
            }
        }
    }

    /// Unregisters the active accelerator (idempotent when nothing is registered).
    pub fn unregister(&self) -> CaptureResult<HotkeyStatus> {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.release(&mut guard)?;
        guard.last_error = None;
        Ok(self.status_unlocked(&guard))
    }

    fn release(&self, guard: &mut ManagerState) -> CaptureResult<()> {
        // Revoke queued presses even if the worker never acknowledges.
        // Its FIFO processes cleanup after any outstanding command.
        if let Some(registration) = guard.registration.take() {
            registration.revoke();
        }
        if let Some(chord) = &guard.reserved {
            if let Err(error) = self.registrar.unregister(chord) {
                guard.last_error = Some("hotkey_release_pending".into());
                return Err(error);
            }
            guard.reserved = None;
        }
        Ok(())
    }

    fn status_unlocked(&self, guard: &ManagerState) -> HotkeyStatus {
        HotkeyStatus {
            supported: self.registrar.supported(),
            accelerator: guard
                .reserved
                .clone()
                .filter(|_| guard.registration.is_some() && !self.closed.load(Ordering::Acquire)),
            backend: self.registrar.backend_name().to_string(),
            error: guard.last_error.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    struct PausedRegistrar {
        started: mpsc::Sender<Registration>,
        resume: Mutex<mpsc::Receiver<()>>,
        released: mpsc::Sender<String>,
    }

    impl HotkeyRegistrar for PausedRegistrar {
        fn backend_name(&self) -> &str {
            "paused"
        }

        fn register(&self, _: &str) -> CaptureResult<()> {
            unreachable!()
        }

        fn register_bound(&self, _: &str, key: Registration) -> CaptureResult<()> {
            self.started.send(key).unwrap();
            self.resume
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(3))
                .unwrap();
            Ok(())
        }

        fn unregister(&self, chord: &str) -> CaptureResult<()> {
            self.released.send(chord.to_owned()).unwrap();
            Ok(())
        }
    }

    #[test]
    fn hotkey_exit_returns_before_stalled_register_and_cleans_up_late_success() {
        let (started, key) = mpsc::channel();
        let (resume, wait) = mpsc::channel();
        let (released, cleanup) = mpsc::channel();
        let manager = Arc::new(HotkeyManager::new(Arc::new(PausedRegistrar {
            started,
            resume: Mutex::new(wait),
            released,
        })));
        let timeout = Duration::from_secs(2);
        std::thread::scope(|s| {
            let pending = s.spawn(|| manager.register("Alt+F8"));
            let key = key.recv_timeout(timeout).unwrap();
            manager.shutdown();
            resume.send(()).unwrap();
            assert_eq!(
                pending.join().unwrap().unwrap_err().code,
                "hotkey_unavailable"
            );
            assert!(manager.press(&key).is_none());
            assert_eq!(cleanup.recv_timeout(timeout).unwrap(), "Alt+F8");
            assert_eq!(manager.status().accelerator, None);
        });
    }

    // A worker can apply a command even though its acknowledgement timed out.
    // Model the original worker's idempotent same-chord registration: it
    // retains the old identity unless an unregister actually ran first.
    #[derive(Default)]
    struct DelayedRegistrar {
        binding: Mutex<Option<(String, Registration)>>,
        registrations: std::sync::atomic::AtomicUsize,
        lose_register_reply: AtomicBool,
        lose_unregister_reply: AtomicBool,
    }

    impl DelayedRegistrar {
        fn key(&self) -> Registration {
            self.binding.lock().unwrap().as_ref().unwrap().1.clone()
        }

        fn timeout() -> CaptureCommandError {
            CaptureCommandError::new("hotkey_unavailable", "No acknowledgement")
        }
    }

    impl HotkeyRegistrar for DelayedRegistrar {
        fn backend_name(&self) -> &str {
            "delayed"
        }

        fn register(&self, _: &str) -> CaptureResult<()> {
            unreachable!()
        }

        fn register_bound(&self, chord: &str, key: Registration) -> CaptureResult<()> {
            self.registrations.fetch_add(1, Ordering::SeqCst);
            let mut slot = self.binding.lock().unwrap();
            let (current, _) = slot.get_or_insert_with(|| (chord.to_owned(), key));
            assert_eq!(current, chord, "previous chord still reserved");
            if self.lose_register_reply.swap(false, Ordering::SeqCst) {
                return Err(Self::timeout());
            }
            Ok(())
        }

        fn unregister(&self, chord: &str) -> CaptureResult<()> {
            if self.lose_unregister_reply.swap(false, Ordering::SeqCst) {
                return Err(Self::timeout());
            }
            let removed = self.binding.lock().unwrap().take();
            if let Some((current, _)) = removed {
                assert_eq!(current, chord);
            }
            Ok(())
        }
    }

    #[test]
    fn hotkey_failed_release_is_visible_and_retry_only_unregisters() {
        let worker = Arc::new(DelayedRegistrar::default());
        let manager = HotkeyManager::new(worker.clone());
        manager.register(DEFAULT_SCREENSHOT_HOTKEY).unwrap();
        let old = worker.key();
        let queued = manager.press(&old).unwrap();
        let binding = Binding::new(1, 6, 52, old.clone());
        for _ in 0..2 {
            worker.lose_unregister_reply.store(true, Ordering::SeqCst);
            manager.unregister().unwrap_err();
            assert!(worker.binding.lock().unwrap().is_some());
            assert!(!manager.accepts(&queued));
            binding.dispatch(1, (52 << 16) | 6, 0, |_| panic!("revoked callback"));
            let status = manager.status();
            assert_eq!(status.accelerator, None);
            assert_eq!(status.error.as_deref(), Some("hotkey_release_pending"));
        }
        drop(queued);
        assert!(manager.press(&old).is_none());
        for _ in 0..2 {
            let status = manager.unregister().unwrap();
            assert_eq!(status.accelerator, None);
            assert_eq!(status.error, None);
            assert!(worker.binding.lock().unwrap().is_none());
        }
        assert_eq!(worker.registrations.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn hotkey_exit_cleans_up_unconfirmed_reservation() {
        let worker = Arc::new(DelayedRegistrar::default());
        let manager = Arc::new(HotkeyManager::new(worker.clone()));
        worker.lose_register_reply.store(true, Ordering::SeqCst);
        manager.register("Alt+F8").unwrap_err();
        manager.shutdown();
        assert!(worker.binding.lock().unwrap().is_none());
    }

    #[test]
    fn hotkey_late_unregister_revokes_queued_presses_and_rearms_same_chord() {
        let worker = Arc::new(DelayedRegistrar::default());
        let manager = HotkeyManager::new(worker.clone());
        manager.register("Alt+F8").unwrap();
        let old = worker.key();
        let queued = manager.press(&old).unwrap();
        worker.lose_unregister_reply.store(true, Ordering::SeqCst);
        manager.unregister().unwrap_err();
        assert!(!manager.accepts(&queued));
        drop(queued);
        assert!(manager.press(&old).is_none());
        assert_eq!(manager.status().accelerator, None);
        assert_eq!(
            manager.status().error.as_deref(),
            Some("hotkey_release_pending")
        );
        worker.unregister("Alt+F8").unwrap(); // late completion
        let status = manager.register("Alt+F8").unwrap();
        assert_eq!(status.error, None);
        assert!(manager.press(&old).is_none());
        assert!(manager.press(&worker.key()).is_some());
    }

    #[test]
    fn hotkey_lost_register_reply_requires_fresh_binding_on_retry() {
        let worker = Arc::new(DelayedRegistrar::default());
        let manager = HotkeyManager::new(worker.clone());
        worker.lose_register_reply.store(true, Ordering::SeqCst);
        manager.register("Alt+F8").unwrap_err();
        let stale = worker.key();
        assert!(manager.press(&stale).is_none());
        manager.register("Alt+F8").unwrap();
        assert!(manager.press(&stale).is_none());
        assert!(manager.press(&worker.key()).is_some());
    }

    #[test]
    fn hotkey_retries_cleanup_before_switching_or_disabling() {
        let worker = Arc::new(DelayedRegistrar::default());
        let manager = HotkeyManager::new(worker.clone());
        worker.lose_register_reply.store(true, Ordering::SeqCst);
        manager.register("Alt+F8").unwrap_err();
        worker.lose_unregister_reply.store(true, Ordering::SeqCst);
        manager.register("Alt+F9").unwrap_err();
        assert!(manager.press(&worker.key()).is_none());
        manager.register("Alt+F9").unwrap();
        let key = worker.key();
        worker.lose_unregister_reply.store(true, Ordering::SeqCst);
        manager.register("Alt+F8").unwrap_err();
        assert!(manager.press(&key).is_none());
        manager.unregister().unwrap();
        assert!(worker.binding.lock().unwrap().is_none());
    }

    #[test]
    fn hotkey_dispatch_requires_exact_live_thread_message() {
        let key = Registration::default();
        let binding = Binding::new(0x4154, 6, 52, key.clone());
        let chord = (52 << 16) | 6;
        let mut delivered = 0;
        for (id, value, age) in [
            (0x4155, chord, 10),
            (usize::MAX, chord, 10),
            (0x4154, chord ^ 2, 10),
            (0x4154, chord ^ (1 << 16), 10),
            (0x4154, chord, 5000),
        ] {
            binding.dispatch(id, value, age, |_| panic!("invalid event"));
        }
        binding.dispatch(0x4154, chord, 10, |received| {
            assert!(Arc::ptr_eq(&received.0, &key.0));
            delivered += 1;
        });
        assert_eq!(delivered, 1);
    }

    #[test]
    fn hotkey_drops_expired_and_contended_presses_without_waiting() {
        let manager = HotkeyManager::new(Arc::new(UnavailableHotkeyRegistrar));
        let key = Registration::default();
        manager.state.lock().unwrap().registration = Some(key.clone());
        let mut press = manager.press(&key).unwrap();
        press.queued -= MAX_AGE + Duration::from_secs(1);
        assert!(!manager.accepts(&press));
        drop(press);
        let guard = manager.state.lock().unwrap();
        std::thread::scope(|s| {
            s.spawn(|| assert!(manager.press(&key).is_none()));
        });
        drop(guard);
        assert!(manager.accepts(&manager.press(&key).unwrap()));
    }
}
