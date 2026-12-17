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
}
