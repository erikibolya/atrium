//! Pure deterministic fair-share plan computation for P3-01.
//!
//! The planner has no I/O, clock, database or environment access. It consumes a snapshot of active
//! projects, Ready tasks, in-flight lanes, active boost snapshots and worker pool capacity, then:
//!
//! 1. computes each project's effective capacity with the shared `atrium_core::boost` rule under
//!    the global/worker pool cap;
//! 2. allocates new slots with `atrium_core::fair_share::{allocate, choose_next, next_rotation}`
//!    (no fairness arithmetic is re-implemented in SQL or server code);
//! 3. emits an ordered plan over all Ready tasks with per-entry decision, reason, score, rotation
//!    and boost data.
//!
//! Input order is irrelevant: projects and tasks are sorted by stable ids/timestamps/priority
//! before any decision. Paused/draining/deploy-draining projects never receive new slots; their
//! active lanes are still admitted as held rows by the core allocator.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use atrium_core::boost::{BoostSnapshot, combine_boost_capacity};
use atrium_core::redaction::bound_text;
use atrium_core::{
    ProjectId as CoreProjectId, ProjectShare, TaskKind, allocate, choose_next, next_rotation,
};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::queue::ProjectLoopState;
use crate::supervisor::model::{PlanDecision, PlanEntry};

/// Maximum persisted plan entry reason length (aligned with migration CHECK constraint).
pub const MAX_REASON_CHARS: usize = 128;

/// Budget pre-decision supplied by the service after calling the P3-04 gate in the tick tx.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlannerExclusion {
    /// Task stays Ready waiting for budget.
    BudgetWait,
    /// Task was blocked for attention by the budget gate.
    BudgetBlocked,
}

/// One active project snapshot for the pure planner.
#[derive(Debug, Clone)]
pub struct PlannerProject {
    /// Project id.
    pub project_id: Uuid,
    /// Persisted project loop state.
    pub loop_state: ProjectLoopState,
    /// Base per-project capacity before active boosts (project setting or configured default).
    pub base_capacity: u32,
    /// Unreleased temporary boost snapshots loaded through the P3-04 boost service.
    pub boosts: Vec<BoostSnapshot>,
    /// Team-scoped boost snapshots keyed by team id (used for team-level caps/fair-share).
    pub team_boosts: BTreeMap<Uuid, Vec<BoostSnapshot>>,
    /// Active lanes per team at snapshot time.
    pub team_in_flight: BTreeMap<Uuid, u32>,
    /// Active permanent + temporary agent capacity in the project (0 = legacy ungated fallback).
    pub agent_total_capacity: u32,
    /// Active/queued work units consuming project-wide agent capacity at snapshot time.
    pub agent_total_in_flight: u32,
    /// Active agent capacity per `(team, role_key)` scope.
    pub role_capacities: BTreeMap<(Option<Uuid>, String), u32>,
    /// Active/queued work units per `(team, role_key)` scope.
    pub role_in_flight: BTreeMap<(Option<Uuid>, String), u32>,
}

/// One Ready task snapshot for the pure planner.
#[derive(Debug, Clone)]
pub struct PlannerTask {
    /// Task id.
    pub task_id: Uuid,
    /// Owning project.
    pub project_id: Uuid,
    /// Owning team scope when known (team-level caps/fair-share).
    pub team_id: Option<Uuid>,
    /// Task role key used for role/agent capacity gating (legacy roleless tasks stay ungated).
    pub role_key: Option<String>,
    /// Task priority (higher first within a project).
    pub priority: i32,
    /// Creation timestamp (older first within a project on priority ties).
    pub created_at: OffsetDateTime,
    /// Task kind.
    pub kind: TaskKind,
    /// Existing active queued `run_task` command, if a P2 path already enqueued one.
    pub existing_command_id: Option<Uuid>,
    /// Budget exclusion decided by the service before this plan computation.
    pub exclusion: Option<PlannerExclusion>,
    /// Bounded reason detail associated with the exclusion.
    pub exclusion_reason: Option<String>,
}

/// Complete pure planner input.
#[derive(Debug, Clone)]
pub struct PlannerInput {
    /// Explicit decision time in Unix milliseconds (used only by pure boost evaluation).
    pub now_unix_millis: i64,
    /// Total worker pool capacity (slots of available workers).
    pub pool_capacity: u32,
    /// Persisted rotation offset before this tick.
    pub rotation_offset: i32,
    /// True when deploy-wide drain is active (no new scheduling at all).
    pub deploy_draining: bool,
    /// Active project snapshots.
    pub projects: Vec<PlannerProject>,
    /// Ready task snapshots across active projects (children scheduled independently).
    pub tasks: Vec<PlannerTask>,
    /// In-flight tasks/commands/runs per project at snapshot time (may include paused/draining/
    /// archived projects so their held lanes are deducted by the core allocator).
    pub in_flight_by_project: BTreeMap<Uuid, u32>,
}

/// Per-project boost/capacity/share data produced by the planner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannerProjectState {
    /// Project id.
    pub project_id: Uuid,
    /// Persisted loop state.
    pub loop_state: ProjectLoopState,
    /// Base project capacity before boosts.
    pub base_capacity: u32,
    /// Effective project capacity after active boosts and global cap.
    pub effective_capacity: u32,
    /// Boost slots granted after global cap.
    pub boost_granted_slots: u32,
    /// Active boost slots before global cap.
    pub boost_active_slots: u32,
    /// Number of active boosts contributing slots.
    pub boost_active_count: u32,
    /// True when the project was eligible to receive new slots this tick.
    pub eligible: bool,
    /// Fair-share slots at tick start.
    pub slots: u32,
    /// In-flight lanes at tick start.
    pub active: u32,
}

type PlannedTask<'a> = (&'a PlannerTask, PlanDecision, String, Option<Uuid>);

/// Pure planner output.
#[derive(Debug, Clone)]
pub struct PlannerOutput {
    /// Ordered plan entries over all input tasks.
    pub entries: Vec<PlanEntry>,
    /// Rotation offset before the tick.
    pub rotation_before: i32,
    /// Rotation offset after new allocations.
    pub rotation_after: i32,
    /// Core fair-share rows for eligible projects plus held ineligible rows.
    pub shares: Vec<ProjectShare>,
    /// Boost/capacity/share state for every input project.
    pub projects: Vec<PlannerProjectState>,
    /// Tasks selected for a new `run_task` command this tick.
    pub scheduled_new: Vec<Uuid>,
    /// Tasks that already had a queued command and stay scheduled.
    pub scheduled_existing: Vec<Uuid>,
    /// Total in-flight count at snapshot time.
    pub total_in_flight: u32,
}

fn normalized_reason(reason: Option<&str>, fallback: &str) -> String {
    let raw = reason.map(str::trim).filter(|value| !value.is_empty());
    let base = raw.unwrap_or(fallback);
    let bounded = bound_text(base, MAX_REASON_CHARS);
    if bounded.trim().is_empty() {
        bound_text(fallback, MAX_REASON_CHARS)
    } else {
        bounded
    }
}

fn loop_state_str(state: ProjectLoopState) -> &'static str {
    state.as_str()
}

fn to_core(id: Uuid) -> CoreProjectId {
    CoreProjectId::from(id)
}

fn to_uuid(id: CoreProjectId) -> Uuid {
    id.as_uuid()
}

fn task_sort_key(task: &PlannerTask) -> (std::cmp::Reverse<i32>, OffsetDateTime, Uuid) {
    (
        std::cmp::Reverse(task.priority),
        task.created_at,
        task.task_id,
    )
}

type AgentRoleScope = (Uuid, Option<Uuid>, String);

fn task_role_scope(project_id: Uuid, task: &PlannerTask) -> Option<AgentRoleScope> {
    let role_key = task
        .role_key
        .as_deref()
        .map(str::trim)
        .filter(|role| !role.is_empty())?;
    Some((project_id, task.team_id, role_key.to_owned()))
}

fn task_agent_eligible(
    project_id: Uuid,
    task: &PlannerTask,
    agent_total_capacity_by_project: &BTreeMap<Uuid, u32>,
    role_remaining: &BTreeMap<AgentRoleScope, u32>,
    total_remaining: &BTreeMap<Uuid, Option<u32>>,
) -> bool {
    let Some(scope) = task_role_scope(project_id, task) else {
        return true;
    };
    if agent_total_capacity_by_project
        .get(&project_id)
        .copied()
        .unwrap_or(0)
        == 0
    {
        return true;
    }
    if total_remaining.get(&project_id).copied().flatten() == Some(0) {
        return false;
    }
    role_remaining.get(&scope).copied().unwrap_or(0) > 0
}

fn task_agent_capacity_exhausted(
    project_id: Uuid,
    task: &PlannerTask,
    agent_total_capacity_by_project: &BTreeMap<Uuid, u32>,
    role_remaining: &BTreeMap<AgentRoleScope, u32>,
    total_remaining: &BTreeMap<Uuid, Option<u32>>,
) -> bool {
    let Some(scope) = task_role_scope(project_id, task) else {
        return false;
    };
    if agent_total_capacity_by_project
        .get(&project_id)
        .copied()
        .unwrap_or(0)
        == 0
    {
        return false;
    }
    total_remaining.get(&project_id).copied().flatten() == Some(0)
        || role_remaining.get(&scope).copied().unwrap_or(0) == 0
}

/// Computes the deterministic fair-share plan for one tick.
///
/// The result depends only on the multiset of inputs (project/task order is normalized), explicit
/// `now_unix_millis`, rotation offset and boost snapshots. No database or clock is accessed.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn compute_plan(input: &PlannerInput) -> PlannerOutput {
    let rotation_before = input.rotation_offset;

    // Sort projects by id so input permutation never affects ordering.
    let mut projects: Vec<&PlannerProject> = input.projects.iter().collect();
    projects.sort_by_key(|project| project.project_id);

    // Compute effective project capacity with the shared pure boost rule.
    let mut project_states: BTreeMap<Uuid, PlannerProjectState> = BTreeMap::new();
    let mut scheduling_caps: BTreeMap<CoreProjectId, u32> = BTreeMap::new();
    for project in &projects {
        let allocation = combine_boost_capacity(
            project.base_capacity,
            input.pool_capacity,
            &project.boosts,
            input.now_unix_millis,
        );
        let state = PlannerProjectState {
            project_id: project.project_id,
            loop_state: project.loop_state,
            base_capacity: project.base_capacity,
            effective_capacity: allocation.total_capacity,
            boost_granted_slots: allocation.granted_slots,
            boost_active_slots: allocation.active_slots,
            boost_active_count: allocation.active_boost_count,
            eligible: false,
            slots: 0,
            active: 0,
        };
        if project.loop_state == ProjectLoopState::Active && !input.deploy_draining {
            scheduling_caps.insert(to_core(project.project_id), allocation.total_capacity);
        }
        project_states.insert(project.project_id, state);
    }

    // Group Ready tasks by project, deterministically sorted (priority desc, oldest, id).
    let mut tasks_by_project: BTreeMap<Uuid, Vec<&PlannerTask>> = BTreeMap::new();
    for task in &input.tasks {
        if project_states.contains_key(&task.project_id) {
            tasks_by_project
                .entry(task.project_id)
                .or_default()
                .push(task);
        }
    }
    for tasks in tasks_by_project.values_mut() {
        tasks.sort_by_key(|task| task_sort_key(task));
    }

    // Candidate queues only contain tasks that still need a new command.
    let mut candidate_queues: BTreeMap<Uuid, VecDeque<&PlannerTask>> = BTreeMap::new();
    let mut eligible_projects: Vec<CoreProjectId> = Vec::new();
    for (project_id, tasks) in &tasks_by_project {
        let Some(project_state) = project_states.get(project_id) else {
            continue;
        };
        if input.deploy_draining || project_state.loop_state != ProjectLoopState::Active {
            continue;
        }
        let candidates: VecDeque<&PlannerTask> = tasks
            .iter()
            .copied()
            .filter(|task| task.exclusion.is_none() && task.existing_command_id.is_none())
            .collect();
        if !candidates.is_empty() {
            eligible_projects.push(to_core(*project_id));
            candidate_queues.insert(*project_id, candidates);
        }
    }
    eligible_projects.sort();

    // Convert in-flight counts to core ids; include all keys so held lanes of paused/draining/
    // archived projects are deducted from the eligible budget by core::allocate.
    let mut in_flight_core: BTreeMap<CoreProjectId, u32> = BTreeMap::new();
    for (project_id, active) in &input.in_flight_by_project {
        if *active > 0 {
            in_flight_core.insert(to_core(*project_id), *active);
        }
    }
    let in_flight_initial_core = in_flight_core.clone();

    // Baseline fair-share rows for reporting and per-entry scores.
    let shares: Vec<ProjectShare> = allocate(
        &eligible_projects,
        input.pool_capacity,
        &in_flight_initial_core,
        rotation_before,
        Some(&scheduling_caps),
    );
    let mut shares_by_project: BTreeMap<Uuid, ProjectShare> = BTreeMap::new();
    for share in &shares {
        shares_by_project.insert(to_uuid(share.project_id), *share);
    }

    for share in &shares {
        if let Some(state) = project_states.get_mut(&to_uuid(share.project_id)) {
            state.slots = share.slots;
            state.active = share.active;
            state.eligible = share.eligible;
        }
    }
    // Active projects without candidate tasks may still hold in-flight lanes; core returned them
    // as ineligible held rows when active > 0, otherwise keep zeros but mark non-eligible.
    for (project_id, active) in &input.in_flight_by_project {
        if let Some(state) = project_states.get_mut(project_id)
            && !shares_by_project.contains_key(project_id)
        {
            state.active = *active;
        }
    }

    // Team-level caps: when a project has more than one active team, each team may only use its
    // fair base share plus its own team-scoped boosts. Team boosts never inflate another team's
    // allowance, and team-in-flight lanes are accounted separately.
    let mut team_limits: BTreeMap<(Uuid, Uuid), u32> = BTreeMap::new();
    let mut team_active: BTreeMap<(Uuid, Uuid), u32> = BTreeMap::new();
    for project in &input.projects {
        let project_id = project.project_id;
        let Some(share) = shares_by_project.get(&project_id).copied() else {
            continue;
        };
        let mut active_teams: BTreeSet<Uuid> = BTreeSet::new();
        if let Some(tasks) = tasks_by_project.get(&project_id) {
            for task in tasks {
                if let Some(team_id) = task.team_id {
                    active_teams.insert(team_id);
                }
            }
        }
        for team_id in project.team_in_flight.keys() {
            active_teams.insert(*team_id);
        }
        if active_teams.len() <= 1 {
            continue;
        }
        let ordered_teams: Vec<CoreProjectId> = active_teams
            .iter()
            .copied()
            .map(CoreProjectId::from)
            .collect();
        let count = u32::try_from(ordered_teams.len()).unwrap_or(u32::MAX);
        let base_each = project.base_capacity / count;
        let mut remainder = project.base_capacity % count;
        let mut caps: BTreeMap<CoreProjectId, u32> = BTreeMap::new();
        let mut team_in_flight_core: BTreeMap<CoreProjectId, u32> = BTreeMap::new();
        for team_id in &ordered_teams {
            let base_share = if remainder > 0 {
                remainder -= 1;
                base_each.saturating_add(1)
            } else {
                base_each
            };
            let boost_slots = project
                .team_boosts
                .get(&team_id.as_uuid())
                .map_or(0, |boosts| {
                    combine_boost_capacity(0, u32::MAX, boosts, input.now_unix_millis)
                        .total_capacity
                });
            caps.insert(*team_id, base_share.saturating_add(boost_slots));
            let active = project
                .team_in_flight
                .get(&team_id.as_uuid())
                .copied()
                .unwrap_or(0);
            if active > 0 {
                team_in_flight_core.insert(*team_id, active);
            }
            team_active.insert((project_id, team_id.as_uuid()), active);
        }
        let team_shares = allocate(
            &ordered_teams,
            share.slots,
            &team_in_flight_core,
            0,
            Some(&caps),
        );
        for team_share in team_shares {
            team_limits.insert(
                (project_id, to_uuid(team_share.project_id)),
                team_share.slots,
            );
        }
    }

    // Per-role and project-wide agent capacity headroom. Projects with zero active agents and
    // roleless tasks keep the legacy ungated behavior (mirrors queue claim gating).
    let agent_total_capacity_by_project: BTreeMap<Uuid, u32> = input
        .projects
        .iter()
        .map(|project| (project.project_id, project.agent_total_capacity))
        .collect();
    let mut role_remaining: BTreeMap<AgentRoleScope, u32> = BTreeMap::new();
    let mut total_remaining: BTreeMap<Uuid, Option<u32>> = BTreeMap::new();
    for project in &input.projects {
        if project.agent_total_capacity == 0 {
            total_remaining.insert(project.project_id, None);
        } else {
            total_remaining.insert(
                project.project_id,
                Some(
                    project
                        .agent_total_capacity
                        .saturating_sub(project.agent_total_in_flight),
                ),
            );
        }
        for (scope, capacity) in &project.role_capacities {
            let used = project.role_in_flight.get(scope).copied().unwrap_or(0);
            role_remaining.insert(
                (project.project_id, scope.0, scope.1.clone()),
                capacity.saturating_sub(used),
            );
        }
    }

    // Allocate new slots one at a time via core::choose_next and advance rotation with
    // core::next_rotation. Projects whose candidate queue empties leave the eligible subset.
    let mut selected_set: BTreeSet<Uuid> = BTreeSet::new();
    let mut scheduled_new: Vec<Uuid> = Vec::new();
    let mut rotation = rotation_before;
    let mut current_ordered = eligible_projects.clone();
    while !current_ordered.is_empty() {
        current_ordered.retain(|project_id| {
            candidate_queues
                .get(&to_uuid(*project_id))
                .is_some_and(|queue| !queue.is_empty())
        });
        if current_ordered.is_empty() {
            break;
        }
        let Some(chosen) = choose_next(
            &current_ordered,
            &in_flight_core,
            input.pool_capacity,
            rotation,
            Some(&scheduling_caps),
        ) else {
            break;
        };
        let chosen_uuid = to_uuid(chosen);
        let Some(queue) = candidate_queues.get_mut(&chosen_uuid) else {
            break;
        };
        let task_index = queue.iter().position(|task| {
            let team_allows = match task.team_id {
                Some(team_id) => {
                    let limit = team_limits.get(&(chosen_uuid, team_id)).copied();
                    match limit {
                        Some(limit) => {
                            let active = team_active
                                .get(&(chosen_uuid, team_id))
                                .copied()
                                .unwrap_or(0);
                            active < limit
                        }
                        None => true,
                    }
                }
                None => true,
            };
            team_allows
                && task_agent_eligible(
                    chosen_uuid,
                    task,
                    &agent_total_capacity_by_project,
                    &role_remaining,
                    &total_remaining,
                )
        });
        let Some(task_index) = task_index else {
            current_ordered.retain(|project_id| *project_id != chosen);
            continue;
        };
        let Some(task) = queue.remove(task_index) else {
            break;
        };
        selected_set.insert(task.task_id);
        scheduled_new.push(task.task_id);
        if let Some(team_id) = task.team_id
            && team_limits.contains_key(&(chosen_uuid, team_id))
        {
            let active = team_active.entry((chosen_uuid, team_id)).or_insert(0);
            *active = active.saturating_add(1);
        }
        if let Some(scope) = task_role_scope(chosen_uuid, task)
            && agent_total_capacity_by_project
                .get(&chosen_uuid)
                .copied()
                .unwrap_or(0)
                > 0
        {
            if let Some(remaining) = role_remaining.get_mut(&scope) {
                *remaining = remaining.saturating_sub(1);
            }
            if let Some(Some(remaining)) = total_remaining.get_mut(&chosen_uuid) {
                *remaining = remaining.saturating_sub(1);
            }
        }
        *in_flight_core.entry(chosen).or_insert(0) = in_flight_core
            .get(&chosen)
            .copied()
            .unwrap_or(0)
            .saturating_add(1);
        rotation = next_rotation(&current_ordered, Some(chosen), rotation);
    }
    let rotation_after = if scheduled_new.is_empty() {
        // Preserve rotation across empty queues/paused periods.
        rotation_before
    } else {
        rotation
    };

    // Build decision for every Ready task in known projects.
    let mut decided: Vec<PlannedTask<'_>> = Vec::with_capacity(input.tasks.len());
    let mut scheduled_existing: Vec<Uuid> = Vec::new();
    for (project_id, tasks) in &tasks_by_project {
        let Some(project_state) = project_states.get(project_id) else {
            continue;
        };
        for task in tasks {
            let (decision, reason, command_id) = match project_state.loop_state {
                ProjectLoopState::Paused => (
                    PlanDecision::ProjectPaused,
                    "project_paused".to_owned(),
                    None,
                ),
                ProjectLoopState::Draining => (
                    PlanDecision::ProjectDraining,
                    "project_draining".to_owned(),
                    None,
                ),
                ProjectLoopState::Stopped => (
                    PlanDecision::ProjectStopped,
                    "project_stopped".to_owned(),
                    None,
                ),
                ProjectLoopState::Active => {
                    if input.deploy_draining {
                        (
                            PlanDecision::DeployDraining,
                            "deploy_draining".to_owned(),
                            None,
                        )
                    } else {
                        match task.exclusion {
                            Some(PlannerExclusion::BudgetWait) => (
                                PlanDecision::BudgetWait,
                                normalized_reason(task.exclusion_reason.as_deref(), "budget_wait"),
                                None,
                            ),
                            Some(PlannerExclusion::BudgetBlocked) => (
                                PlanDecision::BudgetBlocked,
                                normalized_reason(
                                    task.exclusion_reason.as_deref(),
                                    "budget_blocked",
                                ),
                                None,
                            ),
                            None => {
                                if let Some(command_id) = task.existing_command_id {
                                    scheduled_existing.push(task.task_id);
                                    (
                                        PlanDecision::Scheduled,
                                        "existing_command".to_owned(),
                                        Some(command_id),
                                    )
                                } else if selected_set.contains(&task.task_id) {
                                    (PlanDecision::Scheduled, "new_enqueue".to_owned(), None)
                                } else if task_agent_capacity_exhausted(
                                    *project_id,
                                    task,
                                    &agent_total_capacity_by_project,
                                    &role_remaining,
                                    &total_remaining,
                                ) {
                                    (
                                        PlanDecision::NoCapacity,
                                        "agent_capacity_exhausted".to_owned(),
                                        None,
                                    )
                                } else {
                                    (
                                        PlanDecision::NoCapacity,
                                        "capacity_exhausted".to_owned(),
                                        None,
                                    )
                                }
                            }
                        }
                    }
                }
            };
            decided.push((task, decision, reason, command_id));
        }
    }

    // Fair deterministic task ordering across projects using core::next_rotation as the
    // round-robin cursor. This gives published plan/command priorities a stable fair order.
    let mut project_ids_with_tasks: Vec<CoreProjectId> =
        tasks_by_project.keys().copied().map(to_core).collect();
    project_ids_with_tasks.sort();
    let mut grouped: BTreeMap<Uuid, VecDeque<PlannedTask<'_>>> = BTreeMap::new();
    for item in decided {
        grouped
            .entry(item.0.project_id)
            .or_default()
            .push_back(item);
    }
    let mut entries: Vec<PlanEntry> = Vec::with_capacity(input.tasks.len());
    let count = project_ids_with_tasks.len();
    if count > 0 {
        let mut cursor = next_rotation(&project_ids_with_tasks, None, rotation_after);
        let count_i32 = i32::try_from(count).unwrap_or(i32::MAX);
        while let Some(start) = normalize_cursor(cursor, count_i32, count) {
            let mut found: Option<(CoreProjectId, usize)> = None;
            for step in 0..count {
                let index = (start + step) % count;
                let project_id = project_ids_with_tasks[index];
                if grouped
                    .get(&to_uuid(project_id))
                    .is_some_and(|queue| !queue.is_empty())
                {
                    found = Some((project_id, index));
                    break;
                }
            }
            let Some((project_id, _index)) = found else {
                break;
            };
            let project_uuid = to_uuid(project_id);
            let Some(queue) = grouped.get_mut(&project_uuid) else {
                break;
            };
            let Some((task, decision, reason, command_id)) = queue.pop_front() else {
                break;
            };
            let Some(project_state) = project_states.get(&project_uuid) else {
                break;
            };
            let share = shares_by_project.get(&project_uuid).copied();
            let share_slots = share.map_or(project_state.slots, |row| row.slots);
            let share_active = share.map_or(project_state.active, |row| row.active);
            let score = i64::from(share_slots) - i64::from(share_active);
            let position = u32::try_from(entries.len()).unwrap_or(u32::MAX);
            entries.push(PlanEntry {
                position,
                project_id: project_uuid,
                task_id: task.task_id,
                command_id,
                decision,
                reason: normalized_reason(Some(&reason), decision.as_str()),
                score,
                priority: task.priority,
                task_kind: task.kind.as_str().to_owned(),
                project_loop_state: loop_state_str(project_state.loop_state).to_owned(),
                project_slots: share_slots,
                project_active: share_active,
                project_cap: project_state.effective_capacity,
                boost_slots: project_state.boost_granted_slots,
                boost_active_slots: project_state.boost_active_slots,
                boost_active_count: project_state.boost_active_count,
                rotation_before,
                rotation_after,
            });
            cursor = next_rotation(&project_ids_with_tasks, Some(project_id), cursor);
        }
    }

    let total_in_flight = input
        .in_flight_by_project
        .values()
        .copied()
        .fold(0_u32, u32::saturating_add);
    let mut project_states_vec: Vec<PlannerProjectState> = project_states.into_values().collect();
    project_states_vec.sort_by_key(|state| state.project_id);

    PlannerOutput {
        entries,
        rotation_before,
        rotation_after,
        shares,
        projects: project_states_vec,
        scheduled_new,
        scheduled_existing,
        total_in_flight,
    }
}

fn normalize_cursor(cursor: i32, count_i32: i32, count: usize) -> Option<usize> {
    if count == 0 || count_i32 <= 0 {
        return None;
    }
    let count_i64 = i64::try_from(count).ok()?;
    let normalized = i64::from(cursor).rem_euclid(count_i64);
    usize::try_from(normalized).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixed(seconds: i64) -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(1_800_000_000 + seconds).expect("time")
    }

    fn id(seed: u128) -> Uuid {
        Uuid::from_u128(seed)
    }

    fn project(seed: u128, base: u32, boosts: Vec<BoostSnapshot>) -> PlannerProject {
        PlannerProject {
            project_id: id(seed),
            loop_state: ProjectLoopState::Active,
            base_capacity: base,
            boosts,
            team_boosts: BTreeMap::new(),
            team_in_flight: BTreeMap::new(),
            agent_total_capacity: 0,
            agent_total_in_flight: 0,
            role_capacities: BTreeMap::new(),
            role_in_flight: BTreeMap::new(),
        }
    }

    fn task(seed: u128, project: u128, priority: i32, created: i64) -> PlannerTask {
        PlannerTask {
            task_id: id(seed),
            project_id: id(project),
            team_id: None,
            role_key: None,
            priority,
            created_at: fixed(created),
            kind: TaskKind::Implementation,
            existing_command_id: None,
            exclusion: None,
            exclusion_reason: None,
        }
    }

    #[test]
    fn plan_is_deterministic_and_permutation_independent() {
        let base = PlannerInput {
            now_unix_millis: 1_800_000_000_000,
            pool_capacity: 2,
            rotation_offset: 0,
            deploy_draining: false,
            projects: vec![project(1, 2, Vec::new()), project(2, 2, Vec::new())],
            tasks: vec![task(11, 1, 5, 1), task(12, 1, 1, 2), task(21, 2, 5, 1)],
            in_flight_by_project: BTreeMap::new(),
        };
        let first = compute_plan(&base);
        let mut reversed = base.clone();
        reversed.projects.reverse();
        reversed.tasks.reverse();
        let second = compute_plan(&reversed);
        assert_eq!(first.entries, second.entries);
        assert_eq!(first.rotation_after, second.rotation_after);
        assert_eq!(first.scheduled_new, second.scheduled_new);
        assert_eq!(first.scheduled_new.len(), 2);
        // Within project 1 the higher priority task is selected first.
        let p1_tasks: Vec<Uuid> = first
            .entries
            .iter()
            .filter(|entry| entry.project_id == id(1))
            .map(|entry| entry.task_id)
            .collect();
        assert_eq!(p1_tasks, vec![id(11), id(12)]);
        assert_eq!(
            first.entries[0].decision,
            PlanDecision::Scheduled,
            "first plan entry is scheduled"
        );
    }

    #[test]
    fn boosts_expand_project_cap_within_global_capacity() {
        let now_ms = 1_800_000_000_000;
        let boost = BoostSnapshot {
            slots: 2,
            starts_at_ms: now_ms - 1_000,
            expires_at_ms: now_ms + 60_000,
            revoked_at_ms: None,
            released_at_ms: None,
            released_reason: None,
        };
        let input = PlannerInput {
            now_unix_millis: now_ms,
            pool_capacity: 3,
            rotation_offset: 0,
            deploy_draining: false,
            projects: vec![project(1, 1, Vec::new()), project(2, 1, vec![boost])],
            tasks: vec![
                task(11, 1, 0, 1),
                task(12, 1, 0, 2),
                task(21, 2, 0, 1),
                task(22, 2, 0, 2),
            ],
            in_flight_by_project: BTreeMap::new(),
        };
        let out = compute_plan(&input);
        let state_a = out
            .projects
            .iter()
            .find(|state| state.project_id == id(1))
            .expect("project 1");
        let state_b = out
            .projects
            .iter()
            .find(|state| state.project_id == id(2))
            .expect("project 2");
        assert_eq!(state_a.effective_capacity, 1);
        assert_eq!(state_a.boost_granted_slots, 0);
        assert_eq!(state_b.effective_capacity, 3);
        assert_eq!(state_b.boost_granted_slots, 2);
        assert_eq!(state_b.boost_active_count, 1);
        // Total scheduled entries never exceed pool capacity; boosted project can take two slots
        // while the unboosted project keeps one.
        let scheduled: Vec<&PlanEntry> = out
            .entries
            .iter()
            .filter(|entry| entry.decision == PlanDecision::Scheduled)
            .collect();
        assert_eq!(scheduled.len(), 3);
        let b_scheduled = scheduled
            .iter()
            .filter(|entry| entry.project_id == id(2))
            .count();
        let a_scheduled = scheduled
            .iter()
            .filter(|entry| entry.project_id == id(1))
            .count();
        assert_eq!(a_scheduled, 1);
        assert_eq!(b_scheduled, 2);
        assert!(
            scheduled
                .iter()
                .all(|entry| entry.boost_slots <= 2 && entry.project_cap <= 3)
        );
    }

    #[test]
    fn paused_and_draining_projects_hold_lanes_without_new_slots() {
        let mut paused = project(1, 2, Vec::new());
        paused.loop_state = ProjectLoopState::Paused;
        let mut draining = project(2, 2, Vec::new());
        draining.loop_state = ProjectLoopState::Draining;
        let active = project(3, 2, Vec::new());
        let input = PlannerInput {
            now_unix_millis: 1_800_000_000_000,
            pool_capacity: 2,
            rotation_offset: 0,
            deploy_draining: false,
            projects: vec![paused, draining, active],
            tasks: vec![task(11, 1, 0, 1), task(21, 2, 0, 1), task(31, 3, 0, 1)],
            in_flight_by_project: BTreeMap::from([(id(1), 1)]),
        };
        let out = compute_plan(&input);
        for entry in &out.entries {
            match entry.project_id {
                p if p == id(1) => assert_eq!(entry.decision, PlanDecision::ProjectPaused),
                p if p == id(2) => assert_eq!(entry.decision, PlanDecision::ProjectDraining),
                _ => assert_eq!(entry.decision, PlanDecision::Scheduled),
            }
        }
        // Pool 2 minus one held lane leaves one slot for the active project.
        assert_eq!(out.scheduled_new, vec![id(31)]);
        assert_eq!(out.total_in_flight, 1);
    }

    #[test]
    fn rotation_advances_across_ticks_and_empty_ticks_preserve_state() {
        let now_ms = 1_800_000_000_000;
        let projects = vec![project(1, 2, Vec::new()), project(2, 2, Vec::new())];
        let first = compute_plan(&PlannerInput {
            now_unix_millis: now_ms,
            pool_capacity: 1,
            rotation_offset: 0,
            deploy_draining: false,
            projects: projects.clone(),
            tasks: vec![task(11, 1, 0, 1), task(21, 2, 0, 1)],
            in_flight_by_project: BTreeMap::new(),
        });
        assert_eq!(first.scheduled_new, vec![id(11)]);
        assert_eq!(first.rotation_after, 1);
        let second = compute_plan(&PlannerInput {
            now_unix_millis: now_ms,
            pool_capacity: 1,
            rotation_offset: first.rotation_after,
            deploy_draining: false,
            projects: projects.clone(),
            tasks: vec![task(21, 2, 0, 1)],
            in_flight_by_project: BTreeMap::from([(id(1), 1)]),
        });
        // Capacity full with project 1 held; no new slot, rotation preserved.
        assert_eq!(second.scheduled_new.len(), 0);
        assert_eq!(second.rotation_after, first.rotation_after);
        let third = compute_plan(&PlannerInput {
            now_unix_millis: now_ms,
            pool_capacity: 1,
            rotation_offset: first.rotation_after,
            deploy_draining: false,
            projects,
            tasks: vec![task(21, 2, 0, 1)],
            in_flight_by_project: BTreeMap::new(),
        });
        assert_eq!(third.scheduled_new, vec![id(21)]);
    }

    #[test]
    fn existing_commands_reused_and_budget_excluded_tasks_never_scheduled() {
        let mut waiting = task(12, 1, 1, 2);
        waiting.exclusion = Some(PlannerExclusion::BudgetWait);
        waiting.exclusion_reason = Some("budget_wait:daily_budget_exceeded".to_owned());
        let mut existing = task(11, 1, 5, 1);
        existing.existing_command_id = Some(id(900));
        let input = PlannerInput {
            now_unix_millis: 1_800_000_000_000,
            pool_capacity: 2,
            rotation_offset: 0,
            deploy_draining: false,
            projects: vec![project(1, 2, Vec::new())],
            tasks: vec![existing, waiting],
            in_flight_by_project: BTreeMap::from([(id(1), 1)]),
        };
        let out = compute_plan(&input);
        assert_eq!(out.scheduled_new.len(), 0);
        assert_eq!(out.scheduled_existing, vec![id(11)]);
        let existing_entry = out
            .entries
            .iter()
            .find(|entry| entry.task_id == id(11))
            .expect("existing entry");
        assert_eq!(existing_entry.decision, PlanDecision::Scheduled);
        assert_eq!(existing_entry.command_id, Some(id(900)));
        let waiting_entry = out
            .entries
            .iter()
            .find(|entry| entry.task_id == id(12))
            .expect("waiting entry");
        assert_eq!(waiting_entry.decision, PlanDecision::BudgetWait);
        assert_eq!(waiting_entry.reason, "budget_wait:daily_budget_exceeded");
        assert!(waiting_entry.command_id.is_none());
    }

    #[test]
    fn deploy_drain_schedules_nothing() {
        let out = compute_plan(&PlannerInput {
            now_unix_millis: 1_800_000_000_000,
            pool_capacity: 4,
            rotation_offset: 2,
            deploy_draining: true,
            projects: vec![project(1, 4, Vec::new())],
            tasks: vec![task(11, 1, 0, 1)],
            in_flight_by_project: BTreeMap::new(),
        });
        assert_eq!(out.scheduled_new.len(), 0);
        assert_eq!(out.rotation_after, 2);
        assert_eq!(out.entries[0].decision, PlanDecision::DeployDraining);
    }

    #[test]
    fn team_boosts_do_not_expand_another_teams_fair_share() {
        let now_ms = 1_800_000_000_000;
        let team_a = id(501);
        let team_b = id(502);
        let boost = BoostSnapshot {
            slots: 2,
            starts_at_ms: now_ms - 1_000,
            expires_at_ms: now_ms + 60_000,
            revoked_at_ms: None,
            released_at_ms: None,
            released_reason: None,
        };
        let mut project_a = project(1, 2, vec![boost]);
        project_a.team_boosts = BTreeMap::from([(team_a, vec![boost])]);
        let mut tasks: Vec<PlannerTask> = Vec::new();
        for (seed, team, priority) in [
            (11, team_a, 10),
            (12, team_a, 9),
            (13, team_a, 8),
            (21, team_b, 7),
            (22, team_b, 6),
        ] {
            let mut t = task(
                seed,
                1,
                priority,
                i64::try_from(seed).expect("seed fits in i64"),
            );
            t.team_id = Some(team);
            tasks.push(t);
        }
        let input = PlannerInput {
            now_unix_millis: now_ms,
            pool_capacity: 4,
            rotation_offset: 0,
            deploy_draining: false,
            projects: vec![project_a],
            tasks,
            in_flight_by_project: BTreeMap::new(),
        };
        let out = compute_plan(&input);
        let scheduled_a = out
            .scheduled_new
            .iter()
            .filter(|task_id| [id(11), id(12), id(13)].contains(task_id))
            .count();
        let scheduled_b = out
            .scheduled_new
            .iter()
            .filter(|task_id| [id(21), id(22)].contains(task_id))
            .count();
        assert_eq!(scheduled_a, 3);
        assert_eq!(
            scheduled_b, 1,
            "team A's boost must not expand team B beyond base share"
        );
        assert_eq!(out.scheduled_new.len(), 4);
    }
}
