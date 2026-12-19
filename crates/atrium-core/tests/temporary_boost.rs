//! Temporary boost planner and eligibility tests.

use atrium_core::temporary_boost::{
    TemporaryBoostMode, TemporaryBoostPlanInput, TemporaryBoostRoleAllocation,
    TemporaryBoostStatus, distribute_demand, distribute_roles, plan_temporary_boost,
    temporary_agent_is_eligible, temporary_boost_covers_task, temporary_boost_is_live,
};
use uuid::Uuid;

fn input(requested_agents: u32) -> TemporaryBoostPlanInput {
    TemporaryBoostPlanInput {
        requested_agents,
        max_agents_per_boost: 8,
        max_temporary_agents_per_project: 8,
        active_temporary_agents_in_project: 0,
        permanent_agents_in_project: 2,
        total_permanent_agents: 2,
        active_temporary_agents_global: 0,
        worker_lane_capacity: 6,
        reviewer_reserved_lanes: 1,
        other_ready_projects: 0,
    }
}

#[test]
fn plan_reserves_reviewer_lane_and_never_exceeds_worker_capacity() {
    let plan = plan_temporary_boost(&input(4));
    assert_eq!(plan.worker_lane_capacity, 6);
    assert_eq!(plan.reviewer_reserved_lanes, 1);
    assert_eq!(plan.worker_available_slots, 3);
    assert_eq!(plan.granted_agents, 3);
    assert_eq!(plan.capped_agents(), 1);
    assert!(plan.capped());
    let warning = plan.warning.expect("warning");
    assert!(warning.contains("Capped at 3 of 4"));
    assert!(warning.contains("worker has 6 OpenCode lane(s)"));
    assert!(warning.contains("No additional OpenCode session is opened"));
}

#[test]
fn plan_caps_fair_share_per_boost_and_project_temporary_limit() {
    let mut fair = input(5);
    fair.worker_lane_capacity = 10;
    fair.permanent_agents_in_project = 1;
    fair.total_permanent_agents = 3;
    fair.active_temporary_agents_in_project = 1;
    fair.other_ready_projects = 1;
    let fair_plan = plan_temporary_boost(&fair);
    // 10 lanes - 1 reserved = 9 work lanes; two ready projects => 4 lanes each; project already
    // has 1 permanent + 1 temporary => 2 extra agents of fair share.
    assert_eq!(fair_plan.fair_share_limit, Some(2));
    assert_eq!(fair_plan.granted_agents, 2);
    assert!(
        fair_plan
            .warning
            .as_deref()
            .is_some_and(|text| text.contains("fair share"))
    );

    let mut project = input(3);
    project.worker_lane_capacity = 32;
    project.total_permanent_agents = 0;
    project.permanent_agents_in_project = 0;
    project.active_temporary_agents_in_project = 7;
    project.max_temporary_agents_per_project = 8;
    let project_plan = plan_temporary_boost(&project);
    assert_eq!(project_plan.project_temporary_remaining, 1);
    assert_eq!(project_plan.granted_agents, 1);
    assert!(
        project_plan
            .warning
            .as_deref()
            .is_some_and(|text| text.contains("at most 8 temporary agent"))
    );

    let mut per_boost = input(4);
    per_boost.worker_lane_capacity = 32;
    per_boost.total_permanent_agents = 0;
    per_boost.permanent_agents_in_project = 0;
    per_boost.max_agents_per_boost = 2;
    let per_boost_plan = plan_temporary_boost(&per_boost);
    assert_eq!(per_boost_plan.granted_agents, 2);
    assert!(
        per_boost_plan
            .warning
            .as_deref()
            .is_some_and(|text| text.contains("one boost may request at most 2"))
    );

    // Other ready projects with no remaining fair share block expansion instead of overcommitting.
    let mut shared_out = input(1);
    shared_out.worker_lane_capacity = 4;
    shared_out.total_permanent_agents = 2;
    shared_out.permanent_agents_in_project = 1;
    shared_out.other_ready_projects = 1;
    let blocked = plan_temporary_boost(&shared_out);
    assert_eq!(blocked.granted_agents, 0);
    assert_eq!(blocked.fair_share_limit, Some(0));
    assert_eq!(blocked.capped_agents(), 1);
}

#[test]
fn role_distribution_preserves_request_order_and_round_robins_demand() {
    let requested = vec![
        TemporaryBoostRoleAllocation {
            role_key: "programmer".to_owned(),
            agents: 3,
        },
        TemporaryBoostRoleAllocation {
            role_key: "reviewer".to_owned(),
            agents: 1,
        },
        TemporaryBoostRoleAllocation {
            role_key: "qa".to_owned(),
            agents: 2,
        },
    ];
    assert_eq!(
        distribute_roles(&requested, 2),
        vec![TemporaryBoostRoleAllocation {
            role_key: "programmer".to_owned(),
            agents: 2,
        }]
    );
    assert_eq!(
        distribute_roles(&requested, 4),
        vec![
            TemporaryBoostRoleAllocation {
                role_key: "programmer".to_owned(),
                agents: 3,
            },
            TemporaryBoostRoleAllocation {
                role_key: "reviewer".to_owned(),
                agents: 1,
            },
        ]
    );

    let demand = vec![
        TemporaryBoostRoleAllocation {
            role_key: "programmer".to_owned(),
            agents: 3,
        },
        TemporaryBoostRoleAllocation {
            role_key: "qa".to_owned(),
            agents: 1,
        },
        TemporaryBoostRoleAllocation {
            role_key: "designer".to_owned(),
            agents: 1,
        },
    ];
    assert_eq!(
        distribute_demand(&demand, 4),
        vec![
            TemporaryBoostRoleAllocation {
                role_key: "programmer".to_owned(),
                agents: 2,
            },
            TemporaryBoostRoleAllocation {
                role_key: "qa".to_owned(),
                agents: 1,
            },
            TemporaryBoostRoleAllocation {
                role_key: "designer".to_owned(),
                agents: 1,
            },
        ]
    );
    assert_eq!(
        distribute_demand(&demand, 0),
        [] as [atrium_core::temporary_boost::TemporaryBoostRoleAllocation; 0]
    );
    assert_eq!(
        distribute_demand(&demand, 20)
            .iter()
            .map(|allocation| allocation.agents)
            .sum::<u32>(),
        5
    );
}

#[test]
fn task_set_boost_only_covers_its_immutable_snapshot_and_respects_expiry() {
    let snapshot_task = Uuid::from_u128(1);
    let outside_task = Uuid::from_u128(2);
    assert!(temporary_boost_covers_task(
        TemporaryBoostMode::Duration,
        &[],
        Some(outside_task)
    ));
    assert!(temporary_boost_covers_task(
        TemporaryBoostMode::Auto,
        &[],
        None
    ));
    assert!(temporary_boost_covers_task(
        TemporaryBoostMode::TaskSet,
        &[snapshot_task],
        Some(snapshot_task)
    ));
    assert!(!temporary_boost_covers_task(
        TemporaryBoostMode::TaskSet,
        &[snapshot_task],
        Some(outside_task)
    ));
    assert!(!temporary_boost_covers_task(
        TemporaryBoostMode::TaskSet,
        &[snapshot_task],
        None
    ));

    assert!(temporary_boost_is_live(
        TemporaryBoostStatus::Active,
        Some(200),
        100
    ));
    assert!(!temporary_boost_is_live(
        TemporaryBoostStatus::Active,
        Some(100),
        100
    ));
    assert!(!temporary_boost_is_live(
        TemporaryBoostStatus::Stopped,
        Some(200),
        100
    ));
    assert!(temporary_boost_is_live(
        TemporaryBoostStatus::Active,
        None,
        100
    ));

    assert!(temporary_agent_is_eligible(
        Some(150),
        true,
        TemporaryBoostMode::TaskSet,
        &[snapshot_task],
        Some(snapshot_task),
        100
    ));
    assert!(!temporary_agent_is_eligible(
        Some(100),
        true,
        TemporaryBoostMode::TaskSet,
        &[snapshot_task],
        Some(snapshot_task),
        100
    ));
    assert!(!temporary_agent_is_eligible(
        Some(150),
        false,
        TemporaryBoostMode::Duration,
        &[],
        Some(outside_task),
        100
    ));
    assert!(!temporary_agent_is_eligible(
        Some(150),
        true,
        TemporaryBoostMode::TaskSet,
        &[snapshot_task],
        Some(outside_task),
        100
    ));
}
