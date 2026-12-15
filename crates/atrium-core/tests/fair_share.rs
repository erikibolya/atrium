//! Pure unit tests for `atrium-core` (fair share).

use std::collections::BTreeMap;

use atrium_core::{ProjectId, ProjectShare, allocate, choose_next, evaluate_budget, next_rotation};
use uuid::Uuid;

fn project(seed: u128) -> ProjectId {
    ProjectId::new(Uuid::from_u128(seed))
}

fn ids(count: usize) -> Vec<ProjectId> {
    (1..=count)
        .map(|index| project(u128::try_from(index).expect("index fits")))
        .collect()
}

fn in_flight(entries: &[(ProjectId, u32)]) -> BTreeMap<ProjectId, u32> {
    entries.iter().copied().collect()
}

fn slots(shares: &[ProjectShare]) -> Vec<u32> {
    shares.iter().map(|share| share.slots).collect()
}

#[test]
fn single_project_may_use_full_capacity() {
    let alpha = project(1);
    let shares = allocate(&[alpha], 4, &in_flight(&[(alpha, 4)]), 0, None);
    assert_eq!(shares.len(), 1);
    assert_eq!(shares[0].project_id, alpha);
    assert_eq!(shares[0].slots, 4);
    assert_eq!(shares[0].active, 4);
    assert!(shares[0].eligible);
    assert!(!shares[0].waiting());
    assert!(!shares[0].over_share());
}

#[test]
fn even_split_rotates_remainder_slots() {
    let projects = ids(3);

    let base = allocate(&projects, 5, &in_flight(&[]), 0, None);
    assert_eq!(slots(&base), vec![2, 2, 1]);
    assert_eq!(base[0].project_id, projects[0]);

    let offset_one = allocate(&projects, 5, &in_flight(&[]), 1, None);
    assert_eq!(slots(&offset_one), vec![1, 2, 2]);

    let offset_two = allocate(&projects, 5, &in_flight(&[]), 2, None);
    assert_eq!(slots(&offset_two), vec![2, 1, 2]);

    let two_slots = allocate(&projects, 2, &in_flight(&[]), 0, None);
    assert_eq!(slots(&two_slots), vec![1, 1, 0]);
    assert!(two_slots.iter().all(ProjectShare::waiting));

    let negative = allocate(&projects, 5, &in_flight(&[]), -1, None);
    assert_eq!(slots(&negative), slots(&offset_two));
    let wrapped = allocate(&projects, 5, &in_flight(&[]), 8, None);
    assert_eq!(slots(&wrapped), slots(&offset_two));
}

#[test]
fn zero_capacity_gives_zero_slots_and_marks_projects_waiting() {
    let projects = ids(2);
    let shares = allocate(&projects, 0, &in_flight(&[]), 99, None);
    assert_eq!(slots(&shares), vec![0, 0]);
    for share in &shares {
        assert_eq!(share.slots, 0);
        assert_eq!(share.active, 0);
        assert!(share.eligible);
        assert!(share.waiting());
        assert!(!share.over_share());
    }
}

#[test]
fn empty_eligible_list_returns_only_draining_ineligible_rows_sorted() {
    let alpha = project(1);
    let beta = project(2);
    let gamma = project(3);
    let shares = allocate(
        &[],
        5,
        &in_flight(&[(gamma, 2), (alpha, 1), (beta, 0)]),
        3,
        None,
    );
    assert_eq!(shares.len(), 2);
    assert_eq!(shares[0].project_id, alpha);
    assert_eq!(shares[1].project_id, gamma);
    for share in shares {
        assert_eq!(share.slots, 0);
        assert!(!share.eligible);
        assert!(!share.waiting());
        assert!(!share.over_share());
    }
}

#[test]
fn ineligible_draining_lanes_are_held_and_deducted_from_capacity() {
    let alpha = project(1);
    let beta = project(2);
    let paused = project(9);
    let shares = allocate(
        &[alpha, beta],
        4,
        &in_flight(&[(alpha, 0), (beta, 0), (paused, 2)]),
        0,
        None,
    );
    assert_eq!(shares.len(), 3);
    assert_eq!(slots(&shares[..2]), vec![1, 1]);
    let paused_row = shares[2];
    assert_eq!(paused_row.project_id, paused);
    assert_eq!(paused_row.slots, 0);
    assert_eq!(paused_row.active, 2);
    assert!(!paused_row.eligible);
    assert!(!paused_row.waiting());
    assert!(!paused_row.over_share());

    let over_held = allocate(&[alpha, beta], 1, &in_flight(&[(paused, 2)]), 0, None);
    assert_eq!(slots(&over_held[..2]), vec![0, 0]);
    assert_eq!(over_held[2].active, 2);
    assert_eq!(over_held[2].slots, 0);
}

#[test]
fn waiting_and_over_share_flags_explain_project_state() {
    let alpha = project(1);
    let beta = project(2);
    let shares = allocate(
        &[alpha, beta],
        2,
        &in_flight(&[(alpha, 2), (beta, 0)]),
        0,
        None,
    );
    assert_eq!(shares[0].slots, 1);
    assert_eq!(shares[0].active, 2);
    assert!(shares[0].over_share());
    assert!(!shares[0].waiting());

    assert_eq!(shares[1].slots, 1);
    assert_eq!(shares[1].active, 0);
    assert!(shares[1].waiting());
    assert!(!shares[1].over_share());

    let ineligible_draining = ProjectShare {
        project_id: beta,
        slots: 0,
        active: 5,
        eligible: false,
    };
    assert!(!ineligible_draining.waiting());
    assert!(!ineligible_draining.over_share());

    let at_share = ProjectShare {
        project_id: beta,
        slots: 2,
        active: 2,
        eligible: true,
    };
    assert!(!at_share.waiting());
    assert!(!at_share.over_share());

    let zero_share_waiting = ProjectShare {
        project_id: beta,
        slots: 0,
        active: 0,
        eligible: true,
    };
    assert!(zero_share_waiting.waiting());
}

#[test]
fn per_project_caps_limit_slots_and_redistribute_unused_capacity() {
    let alpha = project(1);
    let beta = project(2);
    let gamma = project(3);

    let caps: BTreeMap<ProjectId, u32> = [(alpha, 1), (beta, 5)].into_iter().collect();
    let shares = allocate(&[alpha, beta], 6, &in_flight(&[]), 0, Some(&caps));
    assert_eq!(slots(&shares), vec![1, 5]);
    assert_eq!(shares.iter().map(|share| share.slots).sum::<u32>(), 6);

    let tight: BTreeMap<ProjectId, u32> = [(alpha, 1), (beta, 1)].into_iter().collect();
    let shares = allocate(&[alpha, beta], 5, &in_flight(&[]), 0, Some(&tight));
    assert_eq!(slots(&shares), vec![1, 1]);
    assert_eq!(shares.iter().map(|share| share.slots).sum::<u32>(), 2);

    let missing_cap: BTreeMap<ProjectId, u32> = [(alpha, 2)].into_iter().collect();
    let shares = allocate(
        &[alpha, beta, gamma],
        5,
        &in_flight(&[]),
        0,
        Some(&missing_cap),
    );
    assert_eq!(slots(&shares), vec![2, 0, 0]);

    let zero_caps: BTreeMap<ProjectId, u32> = [(alpha, 0), (beta, 0)].into_iter().collect();
    let shares = allocate(&[alpha, beta], 4, &in_flight(&[]), 0, Some(&zero_caps));
    assert_eq!(slots(&shares), vec![0, 0]);

    let rotated_caps: BTreeMap<ProjectId, u32> =
        [(alpha, 2), (beta, 2), (gamma, 2)].into_iter().collect();
    let projects = vec![alpha, beta, gamma];
    let zero = allocate(&projects, 4, &in_flight(&[]), 0, Some(&rotated_caps));
    assert_eq!(slots(&zero), vec![2, 1, 1]);
    let one = allocate(&projects, 4, &in_flight(&[]), 1, Some(&rotated_caps));
    assert_eq!(slots(&one), vec![1, 2, 1]);
    let two = allocate(&projects, 4, &in_flight(&[]), 2, Some(&rotated_caps));
    assert_eq!(slots(&two), vec![1, 1, 2]);

    let redistribute: BTreeMap<ProjectId, u32> =
        [(alpha, 1), (beta, 10), (gamma, 10)].into_iter().collect();
    let shares = allocate(&projects, 10, &in_flight(&[]), 0, Some(&redistribute));
    assert_eq!(slots(&shares), vec![1, 5, 4]);
    assert_eq!(shares.iter().map(|share| share.slots).sum::<u32>(), 10);
}

#[test]
fn allocation_invariants_hold_across_capacity_rotation_and_cap_matrix() {
    let projects = ids(4);
    for count in 1..=4 {
        let eligible = &projects[..count];
        let caps_present: BTreeMap<ProjectId, u32> = eligible
            .iter()
            .enumerate()
            .map(|(index, project_id)| {
                let cap = u32::try_from((index % 3) + 1).expect("cap");
                (*project_id, cap)
            })
            .collect();
        for capacity in 0..=10 {
            for offset in -7..=7 {
                let in_flight = in_flight(&[(eligible[0], 2), (project(99), 1)]);
                for caps in [None, Some(&caps_present)] {
                    let shares = allocate(eligible, capacity, &in_flight, offset, caps);
                    let again = allocate(eligible, capacity, &in_flight, offset, caps);
                    assert_eq!(shares, again, "deterministic");

                    let eligible_rows: Vec<ProjectShare> = shares
                        .iter()
                        .filter(|share| share.eligible)
                        .copied()
                        .collect();
                    assert_eq!(eligible_rows.len(), count);
                    for (row, expected_id) in eligible_rows.iter().zip(eligible.iter()) {
                        assert_eq!(row.project_id, *expected_id);
                    }

                    let held: u32 = shares
                        .iter()
                        .filter(|share| !share.eligible)
                        .map(|share| share.active)
                        .sum();
                    assert_eq!(held, 1, "project 4 is draining");
                    let allocated: u32 = eligible_rows.iter().map(|share| share.slots).sum();
                    assert!(
                        allocated <= capacity.saturating_sub(held),
                        "no over-allocation: {allocated} eligible slots for {capacity} slots with {held} held"
                    );

                    if let Some(caps_map) = caps {
                        for row in &eligible_rows {
                            let cap = caps_map.get(&row.project_id).copied().unwrap_or(0);
                            assert!(row.slots <= cap, "cap exceeded: {} > {cap}", row.slots);
                        }
                    } else {
                        let budget = capacity.saturating_sub(held);
                        assert_eq!(
                            allocated, budget,
                            "unlimited split allocates all remaining capacity"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn choose_next_returns_none_for_empty_full_or_zero_capacity_pool() {
    let projects = ids(2);
    let alpha = projects[0];
    assert_eq!(choose_next(&[], &in_flight(&[]), 2, 0, None), None);
    assert_eq!(choose_next(&projects, &in_flight(&[]), 0, 0, None), None);
    assert_eq!(
        choose_next(&projects, &in_flight(&[(alpha, 2)]), 2, 0, None),
        None,
        "total in-flight includes ineligible draining lanes"
    );
    let paused = project(9);
    assert_eq!(
        choose_next(&projects, &in_flight(&[(paused, 2)]), 2, 0, None),
        None
    );
}

#[test]
fn choose_next_serves_projects_in_rotation_order() {
    let projects = ids(3);
    let alpha = projects[0];
    let beta = projects[1];
    let gamma = projects[2];
    let empty = in_flight(&[]);

    assert_eq!(choose_next(&projects, &empty, 1, 0, None), Some(alpha));
    assert_eq!(choose_next(&projects, &empty, 1, 1, None), Some(beta));
    assert_eq!(choose_next(&projects, &empty, 1, 2, None), Some(gamma));
    assert_eq!(choose_next(&projects, &empty, 1, -1, None), Some(gamma));

    // Two free slots with three ready projects: rotation decides who receives the extra slot.
    assert_eq!(choose_next(&projects, &empty, 2, 0, None), Some(alpha));
    assert_eq!(choose_next(&projects, &empty, 2, 1, None), Some(beta));
    assert_eq!(choose_next(&projects, &empty, 2, 2, None), Some(gamma));
}

#[test]
fn rotation_advances_after_served_project_so_waiting_projects_are_not_starved() {
    let projects = ids(3);
    let alpha = projects[0];
    let beta = projects[1];
    let gamma = projects[2];
    let capacity = 1_u32;
    let mut offset = 0_i32;
    let mut served = Vec::new();

    for _ in 0..6 {
        let chosen = choose_next(&projects, &in_flight(&[]), capacity, offset, None)
            .expect("a free slot must be served");
        served.push(chosen);
        offset = next_rotation(&projects, Some(chosen), offset);
    }

    assert_eq!(served, vec![alpha, beta, gamma, alpha, beta, gamma]);
    assert_eq!(next_rotation(&projects, Some(alpha), 0), 1);
    assert_eq!(next_rotation(&projects, Some(beta), 1), 2);
    assert_eq!(next_rotation(&projects, Some(gamma), 2), 0);
}

#[test]
fn choose_next_respects_draining_lanes_and_over_share_drain() {
    let projects = ids(2);
    let alpha = projects[0];
    let beta = projects[1];
    let paused = project(9);

    // Alpha holds both slots while beta is ready; existing runs are not killed but beta must win
    // the next slot once one frees up.
    let shares = allocate(&projects, 2, &in_flight(&[(alpha, 2), (beta, 0)]), 0, None);
    assert!(shares[0].over_share());
    assert!(shares[1].waiting());
    assert_eq!(
        choose_next(&projects, &in_flight(&[(alpha, 2), (beta, 0)]), 2, 0, None),
        None,
        "pool is full while both slots are active"
    );
    assert_eq!(
        choose_next(&projects, &in_flight(&[(alpha, 1), (beta, 0)]), 2, 0, None),
        Some(beta),
        "the freed slot goes to the waiting project, not back to alpha"
    );

    // A draining ineligible project holds one of two slots; alpha is served first in rotation.
    assert_eq!(
        choose_next(&projects, &in_flight(&[(paused, 1)]), 2, 0, None),
        Some(alpha)
    );
    assert_eq!(
        choose_next(
            &projects,
            &in_flight(&[(paused, 1), (alpha, 1)]),
            2,
            0,
            None
        ),
        None
    );
    assert_eq!(
        choose_next(
            &projects,
            &in_flight(&[(paused, 1), (alpha, 0)]),
            2,
            1,
            None
        ),
        Some(beta)
    );
}

#[test]
fn choose_next_never_overclaims_per_project_caps() {
    let alpha = project(1);
    let beta = project(2);
    let caps: BTreeMap<ProjectId, u32> = [(alpha, 1), (beta, 2)].into_iter().collect();

    assert_eq!(
        choose_next(&[alpha, beta], &in_flight(&[]), 1, 0, Some(&caps)),
        Some(alpha),
        "with one slot the rotation serves alpha first"
    );
    assert_eq!(
        choose_next(&[alpha, beta], &in_flight(&[]), 5, 0, Some(&caps)),
        Some(beta),
        "beta has the larger deficit after its two capped slots are allocated"
    );
    assert_eq!(
        choose_next(
            &[alpha, beta],
            &in_flight(&[(alpha, 0), (beta, 1)]),
            5,
            1,
            Some(&caps)
        ),
        Some(beta),
        "equal capped deficits are broken by rotation position"
    );
    assert_eq!(
        choose_next(
            &[alpha, beta],
            &in_flight(&[(alpha, 1), (beta, 2)]),
            5,
            0,
            Some(&caps)
        ),
        None,
        "spare pool slots stay unused when every project reached its cap"
    );
    let no_cap_for_beta: BTreeMap<ProjectId, u32> = [(alpha, 3)].into_iter().collect();
    assert_eq!(
        choose_next(
            &[alpha, beta],
            &in_flight(&[(alpha, 0)]),
            5,
            0,
            Some(&no_cap_for_beta)
        ),
        Some(alpha)
    );
    assert_eq!(
        choose_next(
            &[alpha, beta],
            &in_flight(&[(alpha, 3)]),
            5,
            0,
            Some(&no_cap_for_beta)
        ),
        None,
        "beta has no usable agent cap"
    );
}

#[test]
fn next_rotation_normalizes_offsets_and_handles_empty_or_unknown_projects() {
    let projects = ids(3);
    let alpha = projects[0];
    let beta = projects[1];
    let gamma = projects[2];

    assert_eq!(next_rotation(&[], Some(alpha), 4), 0);
    assert_eq!(next_rotation(&projects, Some(alpha), 0), 1);
    assert_eq!(next_rotation(&projects, Some(beta), 1), 2);
    assert_eq!(next_rotation(&projects, Some(gamma), 2), 0);
    assert_eq!(next_rotation(&projects, Some(project(99)), 4), 1);
    assert_eq!(next_rotation(&projects, Some(project(99)), -1), 2);
    assert_eq!(next_rotation(&projects, Some(project(99)), i32::MAX), 1);
    assert_eq!(next_rotation(&projects, None, 0), 0);
    assert_eq!(next_rotation(&projects, None, 2), 2);
    assert_eq!(next_rotation(&projects, None, -1), 2);
    assert_eq!(next_rotation(&projects, None, i32::MIN), 1);

    for offset in [-100, -4, -1, 0, 1, 4, 100, i32::MIN, i32::MAX] {
        let next = next_rotation(&projects, None, offset);
        assert!((0..3).contains(&next), "offset {offset} -> {next}");
        let chosen = choose_next(&projects, &in_flight(&[]), 1, next, None);
        assert!(chosen.is_some());
    }
}

#[test]
fn fair_share_types_round_trip_through_serde() {
    let alpha = project(1);
    let share = ProjectShare {
        project_id: alpha,
        slots: 2,
        active: 1,
        eligible: true,
    };
    let json = serde_json::to_string(&share).expect("serialize share");
    let back: ProjectShare = serde_json::from_str(&json).expect("deserialize share");
    assert_eq!(back, share);
    assert!(json.contains("\"project_id\""));
    assert!(json.contains("\"slots\":2"));
    assert!(json.contains("\"eligible\":true"));
}

#[test]
fn budget_evaluation_reports_within_and_over_budget() {
    let within = evaluate_budget(100, 200);
    assert!(within.is_within_budget());
    assert!(!within.is_over_budget());
    assert_eq!(within.remaining_micros(), 100);
    assert_eq!(within.over_by_micros(), 0);

    let exact = evaluate_budget(200, 200);
    assert!(exact.is_within_budget());
    assert!(!exact.is_over_budget());
    assert_eq!(exact.remaining_micros(), 0);
    assert_eq!(exact.over_by_micros(), 0);

    let over = evaluate_budget(250, 200);
    assert!(!over.is_within_budget());
    assert!(over.is_over_budget());
    assert_eq!(over.over_by_micros(), 50);
    assert_eq!(over.remaining_micros(), 0);

    let json = serde_json::to_string(&over).expect("serialize budget");
    let back: atrium_core::BudgetEvaluation =
        serde_json::from_str(&json).expect("deserialize budget");
    assert_eq!(back, over);
}
