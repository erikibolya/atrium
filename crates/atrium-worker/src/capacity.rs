//! Hardware-derived worker capacity and the separate heavy build/verify concurrency cap.
//!
//! Ported from the original `AgentAtrium` worker hardware model:
//! - worker capacity (concurrent task/command slots) follows a conservative hardware formula:
//!   `min(max(1, (physical_cores - 1) * 2), max(1, (available_ram - 4 GiB) / 1 GiB))`, clamped to
//!   `1..=12`. An operator override may only lower the recommendation.
//! - heavy build/verify concurrency is an independent cap: default `2`, recommended `2..=4`, hard
//!   ceiling `12`. It is never derived from the worker capacity ceiling.

use std::collections::HashMap;
#[cfg(target_os = "linux")]
use std::fs;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::{Notify, watch};

/// Lowest worker capacity.
pub const MIN_SESSIONS: u32 = 1;
/// Hard ceiling for hardware-recommended worker capacity.
pub const HARD_CEILING_SESSIONS: u32 = 12;
/// Conservative fallback when no hardware profile is available.
pub const DEFAULT_WITHOUT_PROFILE_SESSIONS: u32 = 2;
/// One physical core is reserved for the OS, worker and verify spike.
pub const RESERVE_CORES: u32 = 1;
/// Memory reserved for the OS, worker and verify spike.
pub const RAM_RESERVE_BYTES: u64 = 4 * 1024 * 1024 * 1024;
/// Memory budgeted per API-model session.
pub const RAM_PER_SESSION_BYTES: u64 = 1024 * 1024 * 1024;
/// API sessions wait on the provider, so two sessions are allowed per remaining physical core.
pub const SESSIONS_PER_PHYSICAL_CORE: u32 = 2;
/// Absolute input bound for a worker-capacity override before it is clamped to the recommendation.
pub const MAX_OVERRIDE_SESSIONS: u32 = 64;

/// Lowest heavy build/verify concurrency cap.
pub const MIN_BUILD_CAPACITY: u32 = 1;
/// Conservative default for concurrent heavy build/verify/render executions.
pub const DEFAULT_BUILD_CAPACITY: u32 = 2;
/// Low end of the recommended heavy build/verify range.
pub const RECOMMENDED_BUILD_CAPACITY_MIN: u32 = 2;
/// High end of the recommended heavy build/verify range.
pub const RECOMMENDED_BUILD_CAPACITY_MAX: u32 = 4;
/// Hard ceiling for the heavy build/verify cap.
pub const MAX_BUILD_CAPACITY: u32 = 12;

/// Cheap measurement of the machine visible to the worker process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HardwareProfile {
    /// Logical processors visible to the process.
    pub logical_cores: u32,
    /// Physical cores when the platform exposes them without a heavy query.
    pub physical_cores: Option<u32>,
    /// Total physical memory visible to the process, or `0` when unknown.
    pub total_ram_bytes: u64,
    /// Available memory at probe time, when known.
    pub available_ram_bytes: Option<u64>,
}

impl HardwareProfile {
    /// Probes the visible CPU/memory counters once at worker startup.
    #[must_use]
    pub fn detect() -> Self {
        let logical_cores = std::thread::available_parallelism()
            .map_or(1, |value| u32::try_from(value.get()).unwrap_or(u32::MAX))
            .max(MIN_SESSIONS);

        #[cfg(target_os = "linux")]
        {
            let cpuinfo = fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
            let physical_cores = parse_linux_physical_cores(&cpuinfo, logical_cores);
            let meminfo = fs::read_to_string("/proc/meminfo").ok();
            let (total_ram_bytes, available_ram_bytes) = meminfo
                .as_deref()
                .and_then(parse_linux_meminfo)
                .map_or((0, None), |(total, available)| (total, Some(available)));
            Self {
                logical_cores,
                physical_cores,
                total_ram_bytes,
                available_ram_bytes,
            }
        }

        #[cfg(not(target_os = "linux"))]
        {
            Self {
                logical_cores,
                physical_cores: None,
                total_ram_bytes: 0,
                available_ram_bytes: None,
            }
        }
    }
}

/// Result of applying the hardware formula and an optional operator override.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HardwareCapacityRecommendation {
    /// Hardware formula result before the override.
    pub recommended_sessions: u32,
    /// Capacity the worker actually advertises and claims with.
    pub effective_sessions: u32,
    /// Operator-requested override after input bounding, when present.
    pub override_sessions: Option<u32>,
}

impl HardwareCapacityRecommendation {
    /// True when the operator requested more than the hardware recommends; the effective value is
    /// still clamped to the recommendation.
    #[must_use]
    pub fn override_exceeds_recommendation(&self) -> bool {
        self.override_sessions
            .is_some_and(|requested| requested > self.recommended_sessions)
    }
}

/// Computes the hardware-recommended worker capacity for one profile.
///
/// Physical cores fall back to `ceil(logical / 2)` (conservative SMT assumption) when unknown.
/// Available memory is used when known, otherwise total memory; when neither is known the RAM
/// bound is one session. The result is clamped to `1..=12`.
#[must_use]
pub fn recommended_sessions(profile: &HardwareProfile) -> u32 {
    let logical = profile.logical_cores.max(MIN_SESSIONS);
    let physical = profile
        .physical_cores
        .filter(|value| *value > 0)
        .unwrap_or_else(|| logical.div_ceil(2));
    let cpu_slots = physical
        .saturating_sub(RESERVE_CORES)
        .saturating_mul(SESSIONS_PER_PHYSICAL_CORE)
        .max(MIN_SESSIONS);

    let ram_source = profile
        .available_ram_bytes
        .filter(|value| *value > 0)
        .unwrap_or(profile.total_ram_bytes);
    let ram_slots = if ram_source > 0 {
        let slots = ram_source.saturating_sub(RAM_RESERVE_BYTES) / RAM_PER_SESSION_BYTES;
        u32::try_from(slots).unwrap_or(u32::MAX).max(MIN_SESSIONS)
    } else {
        MIN_SESSIONS
    };

    cpu_slots
        .min(ram_slots)
        .clamp(MIN_SESSIONS, HARD_CEILING_SESSIONS)
}

/// Applies the hardware formula and an optional override that may only lower the recommendation.
#[must_use]
pub fn recommend(
    profile: &HardwareProfile,
    override_sessions: Option<u32>,
) -> HardwareCapacityRecommendation {
    let recommended_sessions = recommended_sessions(profile);
    let requested = override_sessions
        .filter(|value| *value > 0)
        .map(|value| value.min(MAX_OVERRIDE_SESSIONS));
    let effective_sessions = requested.map_or(recommended_sessions, |value| {
        value.min(recommended_sessions).max(MIN_SESSIONS)
    });
    HardwareCapacityRecommendation {
        recommended_sessions,
        effective_sessions,
        override_sessions: requested,
    }
}

/// Parses Linux `/proc/cpuinfo` physical-core count with the `physical id` + `cpu cores` fields.
///
/// Returns `None` when the fields are unavailable; callers then assume two logical processors per
/// physical core. The result never exceeds the visible logical core count.
#[must_use]
pub fn parse_linux_physical_cores(cpuinfo: &str, logical_cores: u32) -> Option<u32> {
    let logical = logical_cores.max(MIN_SESSIONS);
    let mut physical_id: Option<String> = None;
    let mut cores_by_socket: HashMap<String, u32> = HashMap::new();
    for line in cpuinfo.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        if key == "physical id" {
            physical_id = Some(value.to_owned());
        } else if key == "cpu cores"
            && let Some(socket) = physical_id.as_ref()
            && let Ok(cores) = value.parse::<u32>()
            && cores > 0
        {
            cores_by_socket.insert(socket.clone(), cores);
        }
    }
    if cores_by_socket.is_empty() {
        return None;
    }
    let total = cores_by_socket
        .values()
        .fold(0u32, |sum, cores| sum.saturating_add(*cores));
    (total > 0).then(|| total.min(logical))
}

/// Parses Linux `/proc/meminfo` into `(total_bytes, available_bytes)`.
///
/// `MemAvailable` is preferred; when it is missing `MemFree` is used. Returns `None` when total
/// memory cannot be read.
#[must_use]
pub fn parse_linux_meminfo(meminfo: &str) -> Option<(u64, u64)> {
    let mut total_kib: Option<u64> = None;
    let mut available_kib: Option<u64> = None;
    let mut free_kib: Option<u64> = None;
    for line in meminfo.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let Some(kib) = value
            .split_whitespace()
            .next()
            .and_then(|part| part.parse::<u64>().ok())
        else {
            continue;
        };
        match key.trim() {
            "MemTotal" => total_kib = Some(kib),
            "MemAvailable" => available_kib = Some(kib),
            "MemFree" => free_kib = Some(kib),
            _ => {}
        }
    }
    let total_kib = total_kib?;
    if total_kib == 0 {
        return None;
    }
    let available_kib = available_kib
        .filter(|value| *value > 0)
        .or(free_kib)
        .unwrap_or(0);
    Some((
        total_kib.saturating_mul(1024),
        available_kib.saturating_mul(1024),
    ))
}

/// Clamps a configured build/verify concurrency cap into the accepted range.
#[must_use]
pub fn clamp_build_capacity(value: u32) -> u32 {
    value.clamp(MIN_BUILD_CAPACITY, MAX_BUILD_CAPACITY)
}

/// Computes effective worker capacity from the hardware recommendation, the configured baseline
/// (hardware formula with optional `ATRIUM_WORKER_CAPACITY`) and a desirable server override.
///
/// A server override may only lower the hardware recommendation; invalid/zero values are
/// defensively clamped to [`MIN_SESSIONS`]. Clearing the override returns to the configured
/// baseline.
#[must_use]
pub fn effective_sessions_for_override(
    recommended_sessions: u32,
    baseline_sessions: u32,
    override_sessions: Option<u32>,
) -> u32 {
    let recommended = recommended_sessions.max(MIN_SESSIONS);
    let baseline = baseline_sessions.clamp(MIN_SESSIONS, recommended);
    match override_sessions {
        Some(requested) => requested
            .min(MAX_OVERRIDE_SESSIONS)
            .min(recommended)
            .max(MIN_SESSIONS),
        None => baseline,
    }
}

/// Computes effective build capacity from the configured baseline and a desired server override.
/// The override is clamped independently to [`MIN_BUILD_CAPACITY`]..=[`MAX_BUILD_CAPACITY`].
#[must_use]
pub fn effective_build_capacity_for_override(
    baseline_build_capacity: u32,
    override_slots: Option<u32>,
) -> u32 {
    match override_slots {
        Some(requested) => clamp_build_capacity(requested),
        None => clamp_build_capacity(baseline_build_capacity),
    }
}

#[derive(Debug)]
struct BuildLimiterState {
    capacity: u32,
    in_use: u32,
}

/// Live snapshot of worker capacity reported to the server and applied by the runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapacitySnapshot {
    /// Hardware-recommended concurrent command slots.
    pub recommended_sessions: u32,
    /// Effective concurrent command slots.
    pub capacity_sessions: u32,
    /// Applied server capacity override, when present.
    pub capacity_override: Option<u32>,
    /// Effective concurrent build/verify/render slots.
    pub build_capacity: u32,
    /// Applied server build-capacity override, when present.
    pub build_capacity_override: Option<u32>,
}

/// Result of applying a capacity override update from the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapacityChange {
    /// Snapshot before applying the overrides.
    pub previous: CapacitySnapshot,
    /// Snapshot after applying the overrides.
    pub current: CapacitySnapshot,
    /// True when the desired override values changed.
    pub override_changed: bool,
    /// True when effective command capacity changed.
    pub capacity_changed: bool,
    /// True when effective build capacity changed.
    pub build_capacity_changed: bool,
}

impl CapacityChange {
    /// True when any observable capacity state changed.
    #[must_use]
    pub const fn changed(&self) -> bool {
        self.override_changed || self.capacity_changed || self.build_capacity_changed
    }
}

/// Resizable heavy build/verify/render limiter.
///
/// Growing capacity releases waiters immediately. Shrinking capacity never interrupts active
/// builds: in-use permits are kept until released, and new acquisitions wait until active builds
/// drop below the new capacity. The limiter is fair enough via [`Notify::notify_waiters`] plus a
/// re-check loop (no lost wake: `Notified::enable` registers before the state check).
#[derive(Debug)]
pub struct BuildLimiter {
    state: Mutex<BuildLimiterState>,
    notify: Notify,
}

/// Owned permit for one active build/verify/render stage.
#[derive(Debug)]
pub struct BuildPermit {
    limiter: Arc<BuildLimiter>,
}

impl Drop for BuildPermit {
    fn drop(&mut self) {
        if let Ok(mut state) = self.limiter.state.lock() {
            state.in_use = state.in_use.saturating_sub(1);
        }
        self.limiter.notify.notify_waiters();
    }
}

impl BuildLimiter {
    /// Creates a limiter with the clamped initial build capacity.
    #[must_use]
    pub fn new(capacity: u32) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(BuildLimiterState {
                capacity: clamp_build_capacity(capacity),
                in_use: 0,
            }),
            notify: Notify::new(),
        })
    }

    /// Current configured build capacity.
    #[must_use]
    pub fn capacity(&self) -> u32 {
        self.state
            .lock()
            .map_or(MIN_BUILD_CAPACITY, |state| state.capacity)
    }

    /// Number of active build/verify/render permits.
    #[must_use]
    pub fn in_use(&self) -> u32 {
        self.state.lock().map_or(0, |state| state.in_use)
    }

    /// Free build slots right now (`capacity - in_use`, saturating at 0).
    #[must_use]
    pub fn available_slots(&self) -> u32 {
        self.state
            .lock()
            .map_or(0, |state| state.capacity.saturating_sub(state.in_use))
    }

    /// Resizes the limiter safely, returning `(previous, current)` effective capacities.
    pub fn set_capacity(&self, capacity: u32) -> (u32, u32) {
        let next = clamp_build_capacity(capacity);
        let previous = if let Ok(mut state) = self.state.lock() {
            let previous = state.capacity;
            state.capacity = next;
            previous
        } else {
            next
        };
        if next > previous {
            self.notify.notify_waiters();
        }
        (previous, next)
    }

    /// Non-blocking acquisition of one build slot.
    #[must_use]
    pub fn try_acquire(self: &Arc<Self>) -> Option<BuildPermit> {
        let mut state = self.state.lock().ok()?;
        if state.in_use < state.capacity {
            state.in_use = state.in_use.saturating_add(1);
            drop(state);
            Some(BuildPermit {
                limiter: Arc::clone(self),
            })
        } else {
            None
        }
    }

    /// Waits for one build slot to become available (resizable/cancellation-friendly via
    /// `tokio::select!` at the call site).
    pub async fn acquire(self: &Arc<Self>) -> BuildPermit {
        loop {
            let notified = self.notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if let Some(permit) = self.try_acquire() {
                return permit;
            }
            notified.await;
        }
    }
}

/// Runtime capacity controller: atomically exposes effective capacity and applies server
/// overrides from heartbeat/registration responses to claim gating and the resizable build
/// limiter. A `watch` channel notifies observers of changes.
#[derive(Debug)]
pub struct CapacityControl {
    recommended_sessions: u32,
    baseline_sessions: u32,
    baseline_build_capacity: u32,
    capacity_sessions: AtomicU32,
    capacity_override: AtomicU32,
    build_capacity: AtomicU32,
    build_capacity_override: AtomicU32,
    build_limiter: Arc<BuildLimiter>,
    sender: watch::Sender<CapacitySnapshot>,
}

impl CapacityControl {
    /// Creates a controller from the configured hardware recommendation, baseline effective
    /// command capacity and baseline build capacity.
    #[must_use]
    pub fn new(
        recommended_sessions: u32,
        baseline_sessions: u32,
        baseline_build_capacity: u32,
    ) -> Arc<Self> {
        let recommended = recommended_sessions.max(MIN_SESSIONS);
        let baseline_capacity =
            effective_sessions_for_override(recommended, baseline_sessions, None);
        let baseline_build = clamp_build_capacity(baseline_build_capacity);
        let build_limiter = BuildLimiter::new(baseline_build);
        let initial = CapacitySnapshot {
            recommended_sessions: recommended,
            capacity_sessions: baseline_capacity,
            capacity_override: None,
            build_capacity: baseline_build,
            build_capacity_override: None,
        };
        let (sender, _receiver) = watch::channel(initial);
        Arc::new(Self {
            recommended_sessions: recommended,
            baseline_sessions: baseline_capacity,
            baseline_build_capacity: baseline_build,
            capacity_sessions: AtomicU32::new(baseline_capacity),
            capacity_override: AtomicU32::new(0),
            build_capacity: AtomicU32::new(baseline_build),
            build_capacity_override: AtomicU32::new(0),
            build_limiter,
            sender,
        })
    }

    /// Hardware-recommended capacity slots.
    #[must_use]
    pub const fn recommended_sessions(&self) -> u32 {
        self.recommended_sessions
    }

    /// Effective command capacity right now.
    #[must_use]
    pub fn effective_capacity(&self) -> u32 {
        self.capacity_sessions.load(Ordering::SeqCst)
    }

    /// Effective build capacity right now.
    #[must_use]
    pub fn effective_build_capacity(&self) -> u32 {
        self.build_capacity.load(Ordering::SeqCst)
    }

    /// Shared resizable build/verify/render limiter.
    #[must_use]
    pub fn build_limiter(&self) -> Arc<BuildLimiter> {
        Arc::clone(&self.build_limiter)
    }

    /// Current capacity snapshot.
    #[must_use]
    pub fn snapshot(&self) -> CapacitySnapshot {
        let capacity_override = match self.capacity_override.load(Ordering::SeqCst) {
            0 => None,
            value => Some(value),
        };
        let build_capacity_override = match self.build_capacity_override.load(Ordering::SeqCst) {
            0 => None,
            value => Some(value),
        };
        CapacitySnapshot {
            recommended_sessions: self.recommended_sessions,
            capacity_sessions: self.capacity_sessions.load(Ordering::SeqCst),
            capacity_override,
            build_capacity: self.build_capacity.load(Ordering::SeqCst),
            build_capacity_override,
        }
    }

    /// Subscribes to capacity snapshots (returns the current value immediately).
    #[must_use]
    pub fn subscribe(&self) -> watch::Receiver<CapacitySnapshot> {
        self.sender.subscribe()
    }

    /// Applies desired server overrides and updates the build limiter atomically.
    ///
    /// Lowering command capacity stops new claims on the next loop iteration while active runs
    /// continue; raising it makes slots available immediately. Build limiter changes never kill
    /// active builds.
    pub fn apply_overrides(
        &self,
        capacity_override: Option<u32>,
        build_capacity_override: Option<u32>,
    ) -> CapacityChange {
        let previous = self.snapshot();
        let capacity_override = capacity_override.filter(|value| *value > 0);
        let build_capacity_override = build_capacity_override.filter(|value| *value > 0);
        let next_capacity = effective_sessions_for_override(
            self.recommended_sessions,
            self.baseline_sessions,
            capacity_override,
        );
        let next_build = effective_build_capacity_for_override(
            self.baseline_build_capacity,
            build_capacity_override,
        );
        let effective_capacity_override = capacity_override.map(|value| {
            value
                .min(MAX_OVERRIDE_SESSIONS)
                .min(self.recommended_sessions)
                .max(MIN_SESSIONS)
        });
        let effective_build_override = build_capacity_override.map(clamp_build_capacity);
        self.capacity_sessions
            .store(next_capacity, Ordering::SeqCst);
        self.build_capacity.store(next_build, Ordering::SeqCst);
        self.capacity_override
            .store(effective_capacity_override.unwrap_or(0), Ordering::SeqCst);
        self.build_capacity_override
            .store(effective_build_override.unwrap_or(0), Ordering::SeqCst);
        let _ = self.build_limiter.set_capacity(next_build);
        let current = self.snapshot();
        if current != previous {
            self.sender.send_replace(current);
        }
        CapacityChange {
            previous,
            current,
            override_changed: previous.capacity_override != current.capacity_override
                || previous.build_capacity_override != current.build_capacity_override,
            capacity_changed: previous.capacity_sessions != current.capacity_sessions,
            build_capacity_changed: previous.build_capacity != current.build_capacity,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1024 * 1024 * 1024;

    fn profile(
        logical: u32,
        physical: Option<u32>,
        total_ram: u64,
        available_ram: Option<u64>,
    ) -> HardwareProfile {
        HardwareProfile {
            logical_cores: logical,
            physical_cores: physical,
            total_ram_bytes: total_ram,
            available_ram_bytes: available_ram,
        }
    }

    #[test]
    fn recommendation_uses_tighter_of_cpu_and_ram() {
        let profile = profile(16, Some(8), 32 * GIB, Some(32 * GIB));
        let recommendation = recommend(&profile, None);
        assert_eq!(recommendation.recommended_sessions, 12);
        assert_eq!(recommendation.effective_sessions, 12);
    }

    #[test]
    fn recommendation_is_ram_bound_on_many_core_small_machine() {
        let profile = profile(32, Some(16), 8 * GIB, Some(8 * GIB));
        assert_eq!(recommended_sessions(&profile), 4);
    }

    #[test]
    fn recommendation_assumes_hyperthreading_when_physical_cores_unknown() {
        let profile = profile(8, None, 64 * GIB, Some(64 * GIB));
        assert_eq!(recommended_sessions(&profile), 6);
    }

    #[test]
    fn recommendation_respects_hard_ceiling() {
        let profile = profile(128, Some(64), 512 * GIB, Some(512 * GIB));
        assert_eq!(recommended_sessions(&profile), HARD_CEILING_SESSIONS);
    }

    #[test]
    fn recommendation_falls_back_when_memory_is_unknown() {
        let profile = profile(16, Some(8), 0, None);
        assert_eq!(recommended_sessions(&profile), MIN_SESSIONS);
    }

    #[test]
    fn recommendation_prefers_available_over_total_memory() {
        let profile = profile(16, Some(8), 64 * GIB, Some(10 * GIB));
        assert_eq!(recommended_sessions(&profile), 6);
    }

    #[test]
    fn override_lowers_capacity_and_cannot_widen_the_machine() {
        let profile = profile(16, Some(8), 32 * GIB, Some(32 * GIB));
        let lowered = recommend(&profile, Some(2));
        assert_eq!(lowered.recommended_sessions, 12);
        assert_eq!(lowered.effective_sessions, 2);
        assert!(!lowered.override_exceeds_recommendation());

        let widened = recommend(&profile, Some(20));
        assert_eq!(widened.effective_sessions, 12);
        assert_eq!(widened.override_sessions, Some(20));
        assert!(widened.override_exceeds_recommendation());
    }

    #[test]
    fn clearing_override_returns_to_recommendation() {
        let profile = profile(16, Some(8), 32 * GIB, Some(32 * GIB));
        let recommendation = recommend(&profile, None);
        assert_eq!(recommendation.effective_sessions, 12);
        assert_eq!(recommendation.override_sessions, None);
    }

    #[test]
    fn linux_cpuinfo_parser_reads_physical_cores_and_caps_at_logical() {
        let cpuinfo = "\
processor\t: 0
physical id\t: 0
cpu cores\t: 4
processor\t: 1
physical id\t: 0
cpu cores\t: 4
processor\t: 2
physical id\t: 0
cpu cores\t: 4
";
        assert_eq!(parse_linux_physical_cores(cpuinfo, 8), Some(4));
        assert_eq!(parse_linux_physical_cores(cpuinfo, 2), Some(2));
        assert_eq!(parse_linux_physical_cores("processor: 0\n", 8), None);
    }

    #[test]
    fn linux_meminfo_parser_reads_total_and_available_or_free() {
        let meminfo = "\
MemTotal:       16379544 kB
MemFree:         1000000 kB
MemAvailable:   13816416 kB
";
        let (total, available) = parse_linux_meminfo(meminfo).expect("meminfo");
        assert_eq!(total, 16_379_544 * 1024);
        assert_eq!(available, 13_816_416 * 1024);

        let free_only = "MemTotal: 8000000 kB\nMemFree: 2000000 kB\n";
        let (_, available) = parse_linux_meminfo(free_only).expect("free fallback");
        assert_eq!(available, 2_000_000 * 1024);
        assert!(parse_linux_meminfo("MemTotal: 0 kB\n").is_none());
    }

    #[test]
    fn build_capacity_is_clamped_independently() {
        assert_eq!(clamp_build_capacity(0), MIN_BUILD_CAPACITY);
        assert_eq!(clamp_build_capacity(4), 4);
        assert_eq!(clamp_build_capacity(99), MAX_BUILD_CAPACITY);
    }

    #[test]
    fn server_override_lowers_within_recommendation_and_clear_returns_to_baseline() {
        assert_eq!(effective_sessions_for_override(6, 6, Some(2)), 2);
        assert_eq!(
            effective_sessions_for_override(6, 4, Some(20)),
            6,
            "override never widens past the hardware recommendation"
        );
        assert_eq!(
            effective_sessions_for_override(6, 3, None),
            3,
            "clearing the override returns to the configured baseline"
        );
        assert_eq!(effective_sessions_for_override(6, 6, Some(0)), MIN_SESSIONS);
        assert_eq!(effective_build_capacity_for_override(2, Some(4)), 4);
        assert_eq!(effective_build_capacity_for_override(2, Some(0)), 1);
        assert_eq!(effective_build_capacity_for_override(3, None), 3);
    }

    #[tokio::test]
    async fn resizable_build_limiter_grows_and_shrinks_without_killing_active_builds() {
        let limiter = BuildLimiter::new(1);
        let first = limiter.try_acquire().expect("first slot");
        assert!(limiter.try_acquire().is_none());
        assert_eq!(limiter.available_slots(), 0);

        // Raising capacity adds slots immediately.
        let (previous, current) = limiter.set_capacity(3);
        assert_eq!((previous, current), (1, 3));
        assert_eq!(limiter.available_slots(), 2);
        let second = limiter.try_acquire().expect("second slot");
        let third = limiter.try_acquire().expect("third slot");
        assert!(limiter.try_acquire().is_none());

        // Lowering capacity while 3 builds are active does not revoke their permits.
        assert_eq!(limiter.set_capacity(1), (3, 1));
        assert_eq!(limiter.in_use(), 3);
        assert_eq!(limiter.available_slots(), 0);
        let mut waiter = {
            let limiter = Arc::clone(&limiter);
            tokio::spawn(async move { limiter.acquire().await })
        };
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
        assert!(
            !waiter.is_finished(),
            "no new build while 3 active > capacity 1"
        );
        drop(first);
        drop(second);
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
        assert!(
            !waiter.is_finished(),
            "still 1 active build at capacity 1; waiter must not acquire"
        );
        drop(third);
        let permit = tokio::time::timeout(std::time::Duration::from_secs(1), &mut waiter)
            .await
            .expect("waiter wakes when active builds drop")
            .expect("join");
        assert_eq!(limiter.in_use(), 1);
        drop(permit);
        assert_eq!(limiter.available_slots(), 1);
    }

    #[test]
    fn capacity_control_applies_overrides_atomically_and_notifies_watch_observers() {
        let control = CapacityControl::new(6, 4, 2);
        let initial = control.snapshot();
        assert_eq!(initial.capacity_sessions, 4);
        assert_eq!(initial.build_capacity, 2);
        assert_eq!(initial.recommended_sessions, 6);
        let receiver = control.subscribe();
        let change = control.apply_overrides(Some(2), Some(4));
        assert!(change.changed());
        assert!(change.capacity_changed);
        assert!(change.build_capacity_changed);
        assert!(change.override_changed);
        assert_eq!(change.previous.capacity_sessions, 4);
        assert_eq!(change.current.capacity_sessions, 2);
        assert_eq!(change.current.build_capacity, 4);
        assert_eq!(control.effective_capacity(), 2);
        assert_eq!(control.effective_build_capacity(), 4);
        assert_eq!(control.build_limiter().capacity(), 4);
        assert!(receiver.has_changed().expect("watch changed"));
        assert_eq!(receiver.borrow().capacity_sessions, 2);

        let clamped = control.apply_overrides(Some(12), Some(9));
        assert_eq!(clamped.current.capacity_sessions, 6);
        assert_eq!(clamped.current.build_capacity, 9_u32.clamp(1, 12));
        let cleared = control.apply_overrides(None, None);
        assert_eq!(cleared.current.capacity_sessions, 4);
        assert_eq!(cleared.current.capacity_override, None);
        assert_eq!(cleared.current.build_capacity, 2);
        assert_eq!(cleared.current.build_capacity_override, None);
        assert_eq!(control.build_limiter().capacity(), 2);
        let noop = control.apply_overrides(None, None);
        assert!(!noop.changed());
    }
}
