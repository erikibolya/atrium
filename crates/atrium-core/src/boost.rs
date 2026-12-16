//! Pure temporary boost evaluation rules for scheduling capacity (P3-04).
//!
//! Temporary boosts add bounded capacity slots to a project for a finite window. This module
//! never reads a clock: callers pass `now` in Unix milliseconds, so activation, expiry, scheduled
//! start and release decisions are deterministic and testable.
//!
//! Rules:
//!
//! - A boost is active while `starts_at <= now < expires_at` and it is neither revoked nor
//!   released. Start is inclusive; expiry is exclusive at `expires_at`.
//! - Revoked, released, expired and not-yet-started boosts never contribute effective capacity.
//! - Slot values are bounded per boost ([`MAX_BOOST_SLOTS_PER_BOOST`]) and per project
//!   ([`MAX_COMBINED_BOOST_SLOTS`]); window durations are bounded by [`MAX_BOOST_DURATION_MS`].
//! - Combined capacity is clamped to an explicit global/worker cap supplied by the caller; no
//!   arithmetic in this module can allocate past that cap.
//! - Release decisions are one-shot: an expired or revoked unreleased boost reports
//!   `should_release = true` with a deterministic [`BoostReleaseReason`]; once the persisted row
//!   records `released_at`, the decision reports `should_release = false` so the server emits its
//!   release event/audit exactly once.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Maximum capacity slots a single temporary boost may grant.
pub const MAX_BOOST_SLOTS_PER_BOOST: u32 = 16;

/// Maximum combined active/scheduled boost slots allowed for one project.
pub const MAX_COMBINED_BOOST_SLOTS: u32 = 64;

/// Maximum temporary boost window duration (7 days) in milliseconds.
pub const MAX_BOOST_DURATION_MS: i64 = 7 * 24 * 60 * 60 * 1_000;

/// Minimum temporary boost window duration in milliseconds (strictly positive).
pub const MIN_BOOST_DURATION_MS: i64 = 1;

/// Kind of temporary boost. Only bounded capacity-slot boosts exist in v1.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoostKind {
    /// Adds a bounded number of scheduling capacity slots for the project.
    #[default]
    CapacitySlots,
}

impl BoostKind {
    /// Returns the stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CapacitySlots => "capacity_slots",
        }
    }
}

impl fmt::Display for BoostKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Evaluated lifecycle status of a temporary boost at an injected `now`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoostStatus {
    /// Created for a future window (`now < starts_at`).
    Scheduled,
    /// Currently in its window (`starts_at <= now < expires_at`).
    Active,
    /// Window elapsed or persisted as expired-released.
    Expired,
    /// Revoked or persisted as revoked-released.
    Revoked,
}

/// Deterministic reason recorded when a boost releases its capacity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoostReleaseReason {
    /// The boost window reached `expires_at`.
    Expired,
    /// A manager/owner revoked the boost before it expired.
    Revoked,
}

/// Input snapshot needed to evaluate one temporary boost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoostSnapshot {
    /// Configured capacity slots (clamped to [`MAX_BOOST_SLOTS_PER_BOOST`] for allocation).
    pub slots: u32,
    /// Inclusive window start in Unix milliseconds.
    pub starts_at_ms: i64,
    /// Exclusive window end in Unix milliseconds.
    pub expires_at_ms: i64,
    /// Revocation timestamp when revoked.
    pub revoked_at_ms: Option<i64>,
    /// Persisted release timestamp when capacity was already released.
    pub released_at_ms: Option<i64>,
    /// Persisted release reason when already released.
    pub released_reason: Option<BoostReleaseReason>,
}

/// Evaluation of one boost at an injected `now`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoostEvaluation {
    /// Lifecycle status at `now`.
    pub status: BoostStatus,
    /// Capacity slots that actually apply (`slots` when active, otherwise zero).
    pub effective_slots: u32,
    /// True when a persisted release must be recorded (expired/revoked and not yet released).
    pub should_release: bool,
    /// Reason for the pending release, when `should_release` is true.
    pub release_reason: Option<BoostReleaseReason>,
    /// Next scheduled lifecycle transition (start for scheduled, expiry for active).
    pub next_transition_at_ms: Option<i64>,
}

impl BoostEvaluation {
    /// True when the boost is active and contributes capacity.
    #[must_use]
    pub const fn is_active(&self) -> bool {
        matches!(self.status, BoostStatus::Active)
    }
}

/// Validation errors for temporary boost grants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
pub enum BoostValidationError {
    /// Slots must be between 1 and [`MAX_BOOST_SLOTS_PER_BOOST`].
    #[error("boost slots must be between 1 and {MAX_BOOST_SLOTS_PER_BOOST}")]
    InvalidSlots,
    /// The window must satisfy `starts_at < expires_at`.
    #[error("boost window must end after it starts")]
    InvalidWindow,
    /// The window duration exceeds [`MAX_BOOST_DURATION_MS`].
    #[error("boost window exceeds the maximum duration")]
    WindowTooLong,
    /// The boost is already expired at the supplied `now`.
    #[error("boost is already expired")]
    AlreadyExpired,
    /// The grant would exceed [`MAX_COMBINED_BOOST_SLOTS`] for the project.
    #[error("project boost capacity would exceed the combined limit")]
    CombinedCapacityExceeded,
}

fn valid_window(starts_at_ms: i64, expires_at_ms: i64) -> bool {
    expires_at_ms > starts_at_ms
}

fn effective_slots(slots: u32) -> u32 {
    slots.min(MAX_BOOST_SLOTS_PER_BOOST)
}

/// Validates a new boost grant window and slot bound at `now_ms`.
///
/// # Errors
///
/// Returns a typed [`BoostValidationError`] for invalid slots, window ordering/duration or an
/// already-expired window.
pub fn validate_boost_grant(
    slots: u32,
    starts_at_ms: i64,
    expires_at_ms: i64,
    now_ms: i64,
) -> Result<(), BoostValidationError> {
    if slots == 0 || slots > MAX_BOOST_SLOTS_PER_BOOST {
        return Err(BoostValidationError::InvalidSlots);
    }
    if !valid_window(starts_at_ms, expires_at_ms) {
        return Err(BoostValidationError::InvalidWindow);
    }
    let duration = expires_at_ms
        .checked_sub(starts_at_ms)
        .ok_or(BoostValidationError::InvalidWindow)?;
    if duration < MIN_BOOST_DURATION_MS {
        return Err(BoostValidationError::InvalidWindow);
    }
    if duration > MAX_BOOST_DURATION_MS {
        return Err(BoostValidationError::WindowTooLong);
    }
    if expires_at_ms <= now_ms {
        return Err(BoostValidationError::AlreadyExpired);
    }
    Ok(())
}

/// Evaluates one boost's status, effective slots and pending release at `now_ms`.
#[must_use]
pub fn evaluate_boost(snapshot: &BoostSnapshot, now_ms: i64) -> BoostEvaluation {
    let released = snapshot.released_at_ms.is_some();
    if released {
        let status = match snapshot.released_reason {
            Some(BoostReleaseReason::Revoked) => BoostStatus::Revoked,
            Some(BoostReleaseReason::Expired) | None => {
                if snapshot.revoked_at_ms.is_some() {
                    BoostStatus::Revoked
                } else {
                    BoostStatus::Expired
                }
            }
        };
        return BoostEvaluation {
            status,
            effective_slots: 0,
            should_release: false,
            release_reason: None,
            next_transition_at_ms: None,
        };
    }
    if snapshot.revoked_at_ms.is_some() {
        return BoostEvaluation {
            status: BoostStatus::Revoked,
            effective_slots: 0,
            should_release: true,
            release_reason: Some(BoostReleaseReason::Revoked),
            next_transition_at_ms: None,
        };
    }
    if now_ms >= snapshot.expires_at_ms
        || !valid_window(snapshot.starts_at_ms, snapshot.expires_at_ms)
    {
        return BoostEvaluation {
            status: BoostStatus::Expired,
            effective_slots: 0,
            should_release: true,
            release_reason: Some(BoostReleaseReason::Expired),
            next_transition_at_ms: None,
        };
    }
    if now_ms < snapshot.starts_at_ms {
        return BoostEvaluation {
            status: BoostStatus::Scheduled,
            effective_slots: 0,
            should_release: false,
            release_reason: None,
            next_transition_at_ms: Some(snapshot.starts_at_ms),
        };
    }
    BoostEvaluation {
        status: BoostStatus::Active,
        effective_slots: effective_slots(snapshot.slots),
        should_release: false,
        release_reason: None,
        next_transition_at_ms: Some(snapshot.expires_at_ms),
    }
}

/// Deterministic one-shot expiry/release decision for one boost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoostReleaseDecision {
    /// True when the server must persist a release transition now.
    pub should_release: bool,
    /// Release reason when `should_release` is true.
    pub reason: Option<BoostReleaseReason>,
    /// Capacity slots released by this transition (zero when nothing is released).
    pub released_slots: u32,
}

impl BoostReleaseDecision {
    /// A no-op release decision.
    pub const NONE: Self = Self {
        should_release: false,
        reason: None,
        released_slots: 0,
    };
}

/// Computes the deterministic release decision for a boost at `now_ms`.
///
/// The decision is idempotent: once `released_at_ms` is set, it reports no pending release.
#[must_use]
pub fn evaluate_boost_release(snapshot: &BoostSnapshot, now_ms: i64) -> BoostReleaseDecision {
    let evaluation = evaluate_boost(snapshot, now_ms);
    if !evaluation.should_release {
        return BoostReleaseDecision::NONE;
    }
    BoostReleaseDecision {
        should_release: true,
        reason: evaluation.release_reason,
        released_slots: effective_slots(snapshot.slots),
    }
}

/// Combined capacity allocation for one project at a point in time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoostCapacityAllocation {
    /// Base project/worker slots before boosts, clamped to `max_capacity`.
    pub base_capacity: u32,
    /// Sum of active boost slots before global capping.
    pub active_slots: u32,
    /// Slots actually granted to the project after capping (`total - base`).
    pub granted_slots: u32,
    /// Final capacity (`min(base + active, max_capacity)`).
    pub total_capacity: u32,
    /// True when active boosts were truncated by the global/worker cap.
    pub capped: bool,
    /// Number of active boosts contributing slots.
    pub active_boost_count: u32,
    /// Earliest expiry among active boosts, used as a wake hint.
    pub next_expiry_at_ms: Option<i64>,
    /// Earliest start among scheduled boosts, used as a wake hint.
    pub next_start_at_ms: Option<i64>,
    /// Earliest transition (active expiry or scheduled start) across unreleased boosts.
    pub next_transition_at_ms: Option<i64>,
}

/// Combines active boosts with a base capacity under an explicit global/worker cap.
///
/// Revoked, released, expired and scheduled boosts never contribute to `active_slots`. The result
/// is independent of input order and never exceeds `max_capacity`.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn combine_boost_capacity(
    base_capacity: u32,
    max_capacity: u32,
    boosts: &[BoostSnapshot],
    now_ms: i64,
) -> BoostCapacityAllocation {
    let base = base_capacity.min(max_capacity);
    let mut active_sum: u128 = 0;
    let mut active_count: u32 = 0;
    let mut next_expiry: Option<i64> = None;
    let mut next_start: Option<i64> = None;
    for boost in boosts {
        let evaluation = evaluate_boost(boost, now_ms);
        match evaluation.status {
            BoostStatus::Active if boost.released_at_ms.is_none() => {
                if evaluation.effective_slots > 0 {
                    active_sum += u128::from(evaluation.effective_slots);
                    active_count = active_count.saturating_add(1);
                    next_expiry = Some(match next_expiry {
                        Some(current) => current.min(boost.expires_at_ms),
                        None => boost.expires_at_ms,
                    });
                }
            }
            BoostStatus::Scheduled if boost.released_at_ms.is_none() => {
                next_start = Some(match next_start {
                    Some(current) => current.min(boost.starts_at_ms),
                    None => boost.starts_at_ms,
                });
            }
            BoostStatus::Active
            | BoostStatus::Scheduled
            | BoostStatus::Expired
            | BoostStatus::Revoked => {}
        }
    }
    let active_slots_u32 = u32::try_from(active_sum).unwrap_or(u32::MAX);
    let requested = u128::from(base) + active_sum;
    let max_u128 = u128::from(max_capacity);
    let total = u32::try_from(requested.min(max_u128)).unwrap_or(max_capacity);
    let granted = total.saturating_sub(base);
    let capped = requested > max_u128;
    let next_transition = match (next_expiry, next_start) {
        (Some(expiry), Some(start)) => Some(expiry.min(start)),
        (Some(expiry), None) => Some(expiry),
        (None, Some(start)) => Some(start),
        (None, None) => None,
    };
    BoostCapacityAllocation {
        base_capacity: base,
        active_slots: active_slots_u32,
        granted_slots: granted,
        total_capacity: total,
        capped,
        active_boost_count: active_count,
        next_expiry_at_ms: next_expiry,
        next_start_at_ms: next_start,
        next_transition_at_ms: next_transition,
    }
}

/// Sums active and scheduled unreleased boost slots for grant validation at `now_ms`.
///
/// Expired, revoked and released boosts are excluded. The result saturates at `u32::MAX`.
#[must_use]
pub fn projected_boost_slots(boosts: &[BoostSnapshot], now_ms: i64) -> u32 {
    let mut total: u128 = 0;
    for boost in boosts {
        if boost.released_at_ms.is_some() {
            continue;
        }
        let evaluation = evaluate_boost(boost, now_ms);
        if matches!(
            evaluation.status,
            BoostStatus::Active | BoostStatus::Scheduled
        ) {
            total += u128::from(effective_slots(boost.slots));
        }
    }
    u32::try_from(total).unwrap_or(u32::MAX)
}

/// Validates that adding `slots` stays within [`MAX_COMBINED_BOOST_SLOTS`].
///
/// # Errors
///
/// Returns [`BoostValidationError::CombinedCapacityExceeded`] when the projected sum exceeds the
/// combined boost bound.
pub fn validate_combined_boost_capacity(
    existing: &[BoostSnapshot],
    slots: u32,
    now_ms: i64,
) -> Result<(), BoostValidationError> {
    let projected = u128::from(projected_boost_slots(existing, now_ms)) + u128::from(slots);
    if projected > u128::from(MAX_COMBINED_BOOST_SLOTS) {
        return Err(BoostValidationError::CombinedCapacityExceeded);
    }
    Ok(())
}
