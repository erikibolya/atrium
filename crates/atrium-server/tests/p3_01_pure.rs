//! P3-01 layer 1 pure tests: deterministic fair-share plan computation, permutation
//! independence, tie-break stability, boosts/caps, rotation state, loop exclusions and config.

#![allow(clippy::too_many_lines, clippy::similar_names)]

use std::collections::BTreeMap;

use atrium_core::TaskKind;
use atrium_core::boost::BoostSnapshot;
use atrium_server::config::{
    ConfigError, DATABASE_URL_ENV, DEPLOY_DRAIN_TIMEOUT_MS_ENV, SUPERVISOR_BASE_PROJECT_SLOTS_ENV,
    SUPERVISOR_ENABLED_ENV, SUPERVISOR_TICK_INTERVAL_MS_ENV, SUPERVISOR_WAKE_FALLBACK_MS_ENV,
    ServerConfig,
};
use atrium_server::queue::ProjectLoopState;
use atrium_server::supervisor::planner::{
    PlannerExclusion, PlannerInput, PlannerProject, PlannerTask, compute_plan,
};
use atrium_server::supervisor::{PlanDecision, SupervisorConfig};
use time::OffsetDateTime;
use uuid::Uuid;

fn fixed(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(1_800_000_000 + seconds).expect("fixed time")
}

fn pid(seed: u128) -> Uuid {
    Uuid::from_u128(seed)
}

fn project(seed: u128, base: u32, boosts: Vec<BoostSnapshot>) -> PlannerProject {
    PlannerProject {
        team_boosts: BTreeMap::new(),
        team_in_flight: BTreeMap::new(),
        agent_total_capacity: 0,
        agent_total_in_flight: 0,
        role_capacities: BTreeMap::new(),
        role_in_flight: BTreeMap::new(),
        project_id: pid(seed),
        loop_state: ProjectLoopState::Active,
        base_capacity: base,
        boosts,
    }
}

fn task(seed: u128, project_seed: u128, priority: i32, created_seconds: i64) -> PlannerTask {
    PlannerTask {
        team_id: None,
        role_key: None,
        task_id: pid(seed),
        project_id: pid(project_seed),
        priority,
        created_at: fixed(created_seconds),
        kind: TaskKind::Implementation,
        existing_command_id: None,
        exclusion: None,
        exclusion_reason: None,
    }
}

fn base_input() -> PlannerInput {
    PlannerInput {
        now_unix_millis: 1_800_000_000_000,
        pool_capacity: 3,
        rotation_offset: 0,
        deploy_draining: false,
        projects: vec![
            project(1, 3, Vec::new()),
            project(2, 3, Vec::new()),
            project(3, 3, Vec::new()),
        ],
        tasks: vec![
            task(11, 1, 5, 1),
            task(12, 1, 5, 2),
            task(21, 2, 5, 1),
            task(31, 3, 1, 1),
            task(32, 3, 9, 0),
        ],
        in_flight_by_project: BTreeMap::new(),
    }
}

#[test]
fn plan_is_permutation_independent_and_tie_breaks_stably() {
    let input = base_input();
    let expected = compute_plan(&input);
    let mut permuted = input.clone();
    permuted.projects.reverse();
    permuted.tasks.reverse();
    let actual = compute_plan(&permuted);
    assert_eq!(expected.entries, actual.entries);
    assert_eq!(expected.scheduled_new, actual.scheduled_new);
    assert_eq!(expected.rotation_after, actual.rotation_after);

    // Higher priority within a project wins; equal priority uses older created_at then task id.
    let project_one: Vec<Uuid> = actual
        .entries
        .iter()
        .filter(|entry| entry.project_id == pid(1))
        .map(|entry| entry.task_id)
        .collect();
    assert_eq!(project_one, vec![pid(11), pid(12)]);
    let project_three: Vec<Uuid> = actual
        .entries
        .iter()
        .filter(|entry| entry.project_id == pid(3))
        .map(|entry| entry.task_id)
        .collect();
    assert_eq!(project_three, vec![pid(32), pid(31)]);

    // Reversing task input order changes nothing at all.
    let mut reordered_ids = input.clone();
    reordered_ids.tasks = vec![
        input.tasks[4].clone(),
        input.tasks[2].clone(),
        input.tasks[0].clone(),
        input.tasks[3].clone(),
        input.tasks[1].clone(),
    ];
    assert_eq!(expected.entries, compute_plan(&reordered_ids).entries);
}

#[test]
fn fair_share_never_over_allocates_capacity_or_project_caps() {
    let input = PlannerInput {
        pool_capacity: 4,
        ..base_input()
    };
    let out = compute_plan(&input);
    let scheduled: Vec<_> = out
        .entries
        .iter()
        .filter(|entry| entry.decision == PlanDecision::Scheduled)
        .collect();
    assert!(
        scheduled.len() <= 4,
        "planned slots cannot exceed pool capacity"
    );
    let per_project = scheduled.iter().fold(BTreeMap::new(), |mut map, entry| {
        *map.entry(entry.project_id).or_insert(0_usize) += 1;
        map
    });
    for (project_id, count) in &per_project {
        assert!(*count <= 4, "project {project_id} exceeded global cap");
    }
    assert!(out.entries.iter().all(|entry| entry.project_cap <= 4));
    let total_slots: u32 = out.projects.iter().map(|state| state.slots).sum();
    assert!(total_slots <= 4);

    // In-flight lanes reduce available capacity; no new slots beyond pool width.
    let busy = PlannerInput {
        pool_capacity: 2,
        in_flight_by_project: BTreeMap::from([(pid(1), 1), (pid(3), 1)]),
        ..base_input()
    };
    let busy_out = compute_plan(&busy);
    assert_eq!(busy_out.scheduled_new.len(), 0);
    assert!(
        busy_out
            .entries
            .iter()
            .all(|entry| entry.decision == PlanDecision::NoCapacity)
    );
}

#[test]
fn boosts_apply_within_global_cap_and_caps_bound_projects() {
    let now_ms = 1_800_000_000_000;
    let active_boost = BoostSnapshot {
        slots: 3,
        starts_at_ms: now_ms - 1_000,
        expires_at_ms: now_ms + 30_000,
        revoked_at_ms: None,
        released_at_ms: None,
        released_reason: None,
    };
    let expired_boost = BoostSnapshot {
        slots: 4,
        starts_at_ms: now_ms - 30_000,
        expires_at_ms: now_ms - 1,
        revoked_at_ms: None,
        released_at_ms: None,
        released_reason: None,
    };
    let revoked_boost = BoostSnapshot {
        slots: 2,
        starts_at_ms: now_ms - 1_000,
        expires_at_ms: now_ms + 30_000,
        revoked_at_ms: Some(now_ms - 500),
        released_at_ms: Some(now_ms - 500),
        released_reason: Some(atrium_core::boost::BoostReleaseReason::Revoked),
    };
    let mut input = PlannerInput {
        now_unix_millis: now_ms,
        pool_capacity: 3,
        rotation_offset: 0,
        deploy_draining: false,
        projects: vec![
            project(1, 1, Vec::new()),
            project(2, 1, vec![active_boost, expired_boost, revoked_boost]),
        ],
        tasks: vec![
            task(11, 1, 0, 1),
            task(12, 1, 0, 2),
            task(21, 2, 0, 1),
            task(22, 2, 0, 2),
            task(23, 2, 0, 3),
        ],
        in_flight_by_project: BTreeMap::new(),
    };
    let out = compute_plan(&input);
    let state_one = out
        .projects
        .iter()
        .find(|state| state.project_id == pid(1))
        .expect("project 1");
    let state_two = out
        .projects
        .iter()
        .find(|state| state.project_id == pid(2))
        .expect("project 2");
    assert_eq!(state_one.effective_capacity, 1);
    assert_eq!(state_two.effective_capacity, 3);
    assert_eq!(state_two.boost_granted_slots, 2);
    assert_eq!(state_two.boost_active_slots, 3);
    assert_eq!(state_two.boost_active_count, 1);
    // Pool capacity 3 is fully used: project 1 gets its one cap slot, project 2 gets two.
    let scheduled: Vec<_> = out
        .entries
        .iter()
        .filter(|entry| entry.decision == PlanDecision::Scheduled)
        .collect();
    assert_eq!(scheduled.len(), 3);
    assert_eq!(
        scheduled
            .iter()
            .filter(|entry| entry.project_id == pid(1))
            .count(),
        1
    );
    assert_eq!(
        scheduled
            .iter()
            .filter(|entry| entry.project_id == pid(2))
            .count(),
        2
    );
    assert!(scheduled.iter().all(|entry| entry.project_cap <= 3));

    // Moving past expiry drops the boost back to base capacity and reports zero boost slots.
    input.now_unix_millis = now_ms + 31_000;
    let expired = compute_plan(&input);
    let expired_state_two = expired
        .projects
        .iter()
        .find(|state| state.project_id == pid(2))
        .expect("project 2");
    assert_eq!(expired_state_two.effective_capacity, 1);
    assert_eq!(expired_state_two.boost_granted_slots, 0);
    assert_eq!(expired_state_two.boost_active_count, 0);
}

#[test]
fn paused_draining_deploy_drain_and_budget_exclusions_are_reported() {
    let mut paused = project(1, 2, Vec::new());
    paused.loop_state = ProjectLoopState::Paused;
    let mut draining = project(2, 2, Vec::new());
    draining.loop_state = ProjectLoopState::Draining;
    let active = project(3, 3, Vec::new());
    let mut waiting = task(31, 3, 5, 1);
    waiting.exclusion = Some(PlannerExclusion::BudgetWait);
    waiting.exclusion_reason = Some("budget_wait:project_budget_exceeded".to_owned());
    let mut blocked = task(32, 3, 9, 2);
    blocked.exclusion = Some(PlannerExclusion::BudgetBlocked);
    blocked.exclusion_reason = Some("budget_blocked:task_budget_exceeded".to_owned());
    let mut existing = task(33, 3, 1, 3);
    existing.existing_command_id = Some(pid(900));
    let input = PlannerInput {
        now_unix_millis: 1_800_000_000_000,
        pool_capacity: 2,
        rotation_offset: 1,
        deploy_draining: false,
        projects: vec![paused, draining, active],
        tasks: vec![
            task(11, 1, 0, 1),
            task(21, 2, 0, 1),
            waiting,
            blocked,
            existing,
        ],
        in_flight_by_project: BTreeMap::from([(pid(1), 1)]),
    };
    let out = compute_plan(&input);
    assert_eq!(out.scheduled_new.len(), 0);
    assert_eq!(out.scheduled_existing, vec![pid(33)]);
    assert_eq!(
        out.entries
            .iter()
            .find(|entry| entry.task_id == pid(11))
            .expect("paused task")
            .decision,
        PlanDecision::ProjectPaused
    );
    assert_eq!(
        out.entries
            .iter()
            .find(|entry| entry.task_id == pid(21))
            .expect("draining task")
            .decision,
        PlanDecision::ProjectDraining
    );
    assert_eq!(
        out.entries
            .iter()
            .find(|entry| entry.task_id == pid(31))
            .expect("waiting task")
            .decision,
        PlanDecision::BudgetWait
    );
    assert_eq!(
        out.entries
            .iter()
            .find(|entry| entry.task_id == pid(32))
            .expect("blocked task")
            .decision,
        PlanDecision::BudgetBlocked
    );
    assert_eq!(
        out.rotation_after, 1,
        "no new allocation preserves rotation"
    );

    let deploy = compute_plan(&PlannerInput {
        deploy_draining: true,
        ..input
    });
    assert!(deploy.entries.iter().all(|entry| matches!(
        entry.decision,
        PlanDecision::ProjectPaused | PlanDecision::ProjectDraining | PlanDecision::DeployDraining
    )));
    assert_eq!(deploy.scheduled_new.len(), 0);
    assert_eq!(deploy.scheduled_existing.len(), 0);
}

#[test]
fn rotation_advances_after_wins_and_survives_empty_ticks() {
    let projects = vec![project(1, 2, Vec::new()), project(2, 2, Vec::new())];
    let first = compute_plan(&PlannerInput {
        now_unix_millis: 1_800_000_000_000,
        pool_capacity: 1,
        rotation_offset: 0,
        deploy_draining: false,
        projects: projects.clone(),
        tasks: vec![task(11, 1, 0, 1), task(21, 2, 0, 1)],
        in_flight_by_project: BTreeMap::new(),
    });
    assert_eq!(first.scheduled_new, vec![pid(11)]);
    assert_eq!(first.rotation_after, 1);

    let empty = compute_plan(&PlannerInput {
        now_unix_millis: 1_800_000_000_000,
        pool_capacity: 1,
        rotation_offset: first.rotation_after,
        deploy_draining: false,
        projects: projects.clone(),
        tasks: Vec::new(),
        in_flight_by_project: BTreeMap::new(),
    });
    assert_eq!(empty.entries.len(), 0);
    assert_eq!(empty.rotation_after, 1);

    let next = compute_plan(&PlannerInput {
        now_unix_millis: 1_800_000_000_000,
        pool_capacity: 1,
        rotation_offset: empty.rotation_after,
        deploy_draining: false,
        projects,
        tasks: vec![task(12, 1, 0, 2), task(22, 2, 0, 2)],
        in_flight_by_project: BTreeMap::new(),
    });
    assert_eq!(
        next.scheduled_new,
        vec![pid(22)],
        "rotation persisted over the empty tick serves the next project"
    );
    assert_eq!(next.rotation_after, 0);
}

#[test]
fn supervisor_config_parses_flags_intervals_and_timeouts() {
    let config = ServerConfig::from_lookup(|name| match name {
        DATABASE_URL_ENV => Some("postgres://atrium:atrium@localhost:5432/atrium_test".to_owned()),
        SUPERVISOR_ENABLED_ENV => Some("false".to_owned()),
        SUPERVISOR_TICK_INTERVAL_MS_ENV => Some("250".to_owned()),
        SUPERVISOR_WAKE_FALLBACK_MS_ENV => Some("750".to_owned()),
        DEPLOY_DRAIN_TIMEOUT_MS_ENV => Some("1234".to_owned()),
        SUPERVISOR_BASE_PROJECT_SLOTS_ENV => Some("2".to_owned()),
        _ => None,
    })
    .expect("valid config");
    assert!(!config.supervisor_enabled());
    assert_eq!(config.supervisor_tick_interval_ms(), 250);
    assert_eq!(config.supervisor_wake_fallback_ms(), 750);
    assert_eq!(config.deploy_drain_timeout_ms(), 1_234);
    assert_eq!(config.supervisor_base_project_slots(), Some(2));
    let parsed = SupervisorConfig::from_server_config(&config);
    assert!(!parsed.enabled);
    assert_eq!(parsed.tick_interval, std::time::Duration::from_millis(250));
    assert_eq!(parsed.wake_fallback, std::time::Duration::from_millis(750));
    assert_eq!(parsed.deploy_drain_timeout_ms(), 1_234);
    assert_eq!(parsed.base_project_capacity, Some(2));

    let defaults = ServerConfig::from_lookup(|name| {
        (name == DATABASE_URL_ENV)
            .then(|| "postgres://atrium:atrium@localhost:5432/atrium_test".to_owned())
    })
    .expect("defaults");
    assert!(defaults.supervisor_enabled());
    assert!(defaults.supervisor_tick_interval_ms() > 0);
    assert!(defaults.supervisor_wake_fallback_ms() > 0);
    assert!(defaults.deploy_drain_timeout_ms() > 0);
    assert_eq!(defaults.supervisor_base_project_slots(), None);

    let bad_bool = ServerConfig::from_lookup(|name| match name {
        DATABASE_URL_ENV => Some("postgres://atrium:atrium@localhost:5432/atrium_test".to_owned()),
        SUPERVISOR_ENABLED_ENV => Some("maybe".to_owned()),
        _ => None,
    })
    .expect_err("invalid bool");
    assert_eq!(
        bad_bool,
        ConfigError::InvalidBoolean(SUPERVISOR_ENABLED_ENV)
    );

    let bad_interval = ServerConfig::from_lookup(|name| match name {
        DATABASE_URL_ENV => Some("postgres://atrium:atrium@localhost:5432/atrium_test".to_owned()),
        SUPERVISOR_TICK_INTERVAL_MS_ENV => Some("0".to_owned()),
        _ => None,
    })
    .expect_err("zero interval invalid");
    assert_eq!(
        bad_interval,
        ConfigError::InvalidPositiveInteger(SUPERVISOR_TICK_INTERVAL_MS_ENV)
    );

    let bad_timeout = ServerConfig::from_lookup(|name| match name {
        DATABASE_URL_ENV => Some("postgres://atrium:atrium@localhost:5432/atrium_test".to_owned()),
        DEPLOY_DRAIN_TIMEOUT_MS_ENV => Some("999999999".to_owned()),
        _ => None,
    })
    .expect_err("out of range timeout");
    assert_eq!(
        bad_timeout,
        ConfigError::OutOfRange(DEPLOY_DRAIN_TIMEOUT_MS_ENV)
    );
}
