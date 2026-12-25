//! Deterministic cross-project fair-share allocation for the bounded supervisor pool.
//!
//! The allocation is a pure function of the ordered eligible project ids, in-flight counts, pool
//! capacity, rotation offset and optional per-project caps. It never reads a clock, database or
//! random source, so the same inputs always produce the same shares.
//!
//! Rules:
//!
//! - Every eligible project receives an even share of the capacity left after draining slots:
//!   `budget / eligible_count`, with the first `budget % eligible_count` projects in rotation
//!   order receiving one extra.
//! - Slots held by ineligible (paused, stopped or excluded) projects that still have in-flight
//!   pipelines are reserved first and reported as held rows; those slots are deducted from the
//!   capacity offered to eligible projects.
//! - When per-project caps are supplied, no project receives more slots than its own cap. Unused
//!   slots are re-run through the remaining projects; slots no eligible project can claim stay
//!   unallocated instead of inflating another project's share. A missing cap means zero.
//! - Slots never exceed capacity, and an eligible project never receives more slots than its cap.
//! - Rotation advances past the last served project (`next_rotation`) so a freed slot goes to the
//!   next waiting project instead of back to the project that just finished.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::ids::ProjectId;

/// One project's allocation at a single scheduling decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectShare {
    /// Project this row describes.
    pub project_id: ProjectId,
    /// Number of builder slots the project may hold under the current pool width.
    pub slots: u32,
    /// Builder pipelines currently in flight for the project.
    pub active: u32,
    /// False for a draining project that is no longer eligible but still holds active lanes.
    pub eligible: bool,
}

impl ProjectShare {
    /// True when an eligible project wants a pipeline it does not hold yet.
    ///
    /// A project with zero slots is waiting too: comparing against `slots` alone would report it
    /// as served. An ineligible draining project is never waiting.
    #[must_use]
    pub const fn waiting(&self) -> bool {
        let minimum = if self.slots == 0 { 1 } else { self.slots };
        self.eligible && self.active < minimum
    }

    /// True when an eligible project still holds more pipelines than its current share.
    ///
    /// Such a project starts nothing new until it drains back to its share; the next freed slot is
    /// offered to a waiting project. Existing runs are never killed.
    #[must_use]
    pub const fn over_share(&self) -> bool {
        self.eligible && self.active > self.slots
    }
}

/// Splits builder capacity across eligible projects in rotation order.
///
/// `ordered_project_ids` must contain unique eligible project ids in the caller's scheduling order
/// (oldest first). `in_flight_by_project` may include ineligible projects; their active lanes are
/// withheld from the eligible budget and returned as ineligible rows sorted by project id.
///
/// `rotation_offset` points at the first project in `ordered_project_ids` to serve; zero is plain
/// oldest-first order and negative values are normalized modulo the project count. The returned
/// vector contains one row per eligible project in the same order as `ordered_project_ids`,
/// followed by the draining ineligible rows.
#[must_use]
pub fn allocate(
    ordered_project_ids: &[ProjectId],
    capacity: u32,
    in_flight_by_project: &BTreeMap<ProjectId, u32>,
    rotation_offset: i32,
    project_capacities: Option<&BTreeMap<ProjectId, u32>>,
) -> Vec<ProjectShare> {
    let eligible: HashSet<ProjectId> = ordered_project_ids.iter().copied().collect();
    let mut held_by_ineligible: u32 = 0;
    let mut ineligible_rows: Vec<ProjectShare> = Vec::new();

    for (&project_id, &active) in in_flight_by_project {
        if active == 0 || eligible.contains(&project_id) {
            continue;
        }

        held_by_ineligible = held_by_ineligible.saturating_add(active);
        ineligible_rows.push(ProjectShare {
            project_id,
            slots: 0,
            active,
            eligible: false,
        });
    }

    ineligible_rows.sort_by_key(|row| row.project_id);

    if ordered_project_ids.is_empty() {
        return ineligible_rows;
    }

    let budget = capacity.saturating_sub(held_by_ineligible);
    let slots = match project_capacities {
        None => split_evenly(budget, ordered_project_ids.len(), rotation_offset),
        Some(capacities) => {
            split_within_caps(budget, ordered_project_ids, capacities, rotation_offset)
        }
    };

    let mut shares = Vec::with_capacity(ordered_project_ids.len() + ineligible_rows.len());
    for (index, &project_id) in ordered_project_ids.iter().enumerate() {
        let active = in_flight_by_project.get(&project_id).copied().unwrap_or(0);
        shares.push(ProjectShare {
            project_id,
            slots: slots[index],
            active,
            eligible: true,
        });
    }
    shares.extend(ineligible_rows);
    shares
}

/// Chooses the project that should receive the next free builder pipeline, or `None` when the pool
/// is full or no project is eligible.
///
/// Among eligible projects below their effective share, the largest deficit (`slots - active`)
/// wins; an equal deficit is broken by rotation position so the next waiting project is served
/// rather than always the oldest one. The effective share already excludes slots held by draining
/// ineligible projects, so a paused run cannot let an older eligible project take every remaining
/// slot while a newer project waits.
///
/// `project_capacities` bounds each project's own roster; with caps, a project already holding its
/// cap is never chosen again and a spare slot no eligible project can claim stays unused.
#[must_use]
pub fn choose_next(
    ordered_project_ids: &[ProjectId],
    in_flight_by_project: &BTreeMap<ProjectId, u32>,
    capacity: u32,
    rotation_offset: i32,
    project_capacities: Option<&BTreeMap<ProjectId, u32>>,
) -> Option<ProjectId> {
    if ordered_project_ids.is_empty() || capacity == 0 {
        return None;
    }

    let total_in_flight = in_flight_by_project
        .values()
        .copied()
        .fold(0_u32, u32::saturating_add);
    if total_in_flight >= capacity {
        return None;
    }

    let shares = allocate(
        ordered_project_ids,
        capacity,
        in_flight_by_project,
        rotation_offset,
        project_capacities,
    );
    let count = ordered_project_ids.len();
    let offset = normalize_offset(rotation_offset, count);
    let mut best: Option<ProjectId> = None;
    let mut best_deficit: i64 = 0;
    let mut best_position: usize = usize::MAX;

    for (index, share) in shares.iter().take(count).enumerate() {
        if !share.eligible {
            continue;
        }

        let active = in_flight_by_project
            .get(&share.project_id)
            .copied()
            .unwrap_or(0);
        let deficit = i64::from(share.slots) - i64::from(active);
        let position = (index + count - offset) % count;

        if deficit > best_deficit
            || (deficit == best_deficit && deficit > 0 && position < best_position)
        {
            best = Some(share.project_id);
            best_deficit = deficit;
            best_position = position;
        }
    }

    if best.is_some() {
        return best;
    }

    // Defensive fallback: every eligible project is at or above its effective share yet the pool
    // still has a free slot. The least busy eligible project below its own cap gets the spare,
    // in rotation order on a tie. A project already holding its cap is never overclaimed.
    let mut fallback: Option<(u32, usize, ProjectId)> = None;
    for (index, &project_id) in ordered_project_ids.iter().enumerate() {
        let active = in_flight_by_project.get(&project_id).copied().unwrap_or(0);
        let cap = match project_capacities {
            None => u32::MAX,
            Some(capacities) => capacities.get(&project_id).copied().unwrap_or(0),
        };
        if active >= cap {
            continue;
        }

        let position = (index + count - offset) % count;
        let candidate = (active, position, project_id);
        let is_better = match fallback {
            None => true,
            Some(current) => (candidate.0, candidate.1) < (current.0, current.1),
        };
        if is_better {
            fallback = Some(candidate);
        }
    }

    fallback.map(|(_, _, project_id)| project_id)
}

/// Chooses the rotation offset for the next scheduling decision: the position just after
/// `last_served_project` in `ordered_project_ids`.
///
/// When the decision served nothing, or the served project is not in the current eligible list,
/// the existing offset is kept (normalized). When the list is empty the result is zero.
#[must_use]
pub fn next_rotation(
    ordered_project_ids: &[ProjectId],
    last_served_project: Option<ProjectId>,
    rotation_offset: i32,
) -> i32 {
    let count = ordered_project_ids.len();
    if count == 0 {
        return 0;
    }

    if let Some(served) = last_served_project
        && let Some(index) = ordered_project_ids
            .iter()
            .position(|&project_id| project_id == served)
    {
        let next = (index + 1) % count;
        return i32::try_from(next).unwrap_or(0);
    }

    let normalized = normalize_offset(rotation_offset, count);
    i32::try_from(normalized).unwrap_or(0)
}

fn split_evenly(budget: u32, count: usize, rotation_offset: i32) -> Vec<u32> {
    let count_u32 = to_u32(count);
    let base = budget / count_u32;
    let remainder = to_usize(budget % count_u32);
    let offset = normalize_offset(rotation_offset, count);
    let mut slots = vec![0_u32; count];

    for (index, slot) in slots.iter_mut().enumerate() {
        let position = (index + count - offset) % count;
        *slot = base + u32::from(position < remainder);
    }

    slots
}

fn split_within_caps(
    budget: u32,
    ordered_project_ids: &[ProjectId],
    project_capacities: &BTreeMap<ProjectId, u32>,
    rotation_offset: i32,
) -> Vec<u32> {
    let count = ordered_project_ids.len();
    let caps: Vec<u32> = ordered_project_ids
        .iter()
        .map(|project_id| project_capacities.get(project_id).copied().unwrap_or(0))
        .collect();
    let mut slots = vec![0_u32; count];
    let mut remaining = budget;
    let mut active: Vec<usize> = (0..count).filter(|&index| caps[index] > 0).collect();
    let offset = normalize_offset(rotation_offset, count);

    while remaining > 0 && !active.is_empty() {
        let active_count = to_u32(active.len());
        let per_project = remaining / active_count;
        if per_project > 0 {
            for &index in &active {
                let headroom = caps[index] - slots[index];
                let added = per_project.min(headroom);
                slots[index] += added;
                remaining -= added;
            }
        }

        let mut singles = if per_project == 0 {
            remaining
        } else {
            remaining % active_count
        };
        let mut rotation_order = active.clone();
        rotation_order.sort_by_key(|&index| (index + count - offset) % count);

        for index in rotation_order {
            if singles == 0 {
                break;
            }
            if slots[index] < caps[index] {
                slots[index] += 1;
                remaining -= 1;
                singles -= 1;
            }
        }

        active.retain(|&index| slots[index] < caps[index]);
    }

    slots
}

fn normalize_offset(rotation_offset: i32, count: usize) -> usize {
    if count == 0 {
        return 0;
    }

    let count_i64 = i64::try_from(count).unwrap_or(i64::MAX);
    let normalized = i64::from(rotation_offset).rem_euclid(count_i64);
    usize::try_from(normalized).unwrap_or(0)
}

fn to_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

fn to_usize(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}
