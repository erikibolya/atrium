//! PostgreSQL-backed supervisor service: deterministic ticks, atomic plan publication, project
//! loop/drain transitions and deploy-wide drain state.

use std::collections::{BTreeMap, BTreeSet};

use atrium_core::TaskKind;
use atrium_core::boost::BoostSnapshot;
use atrium_core::budget::BudgetGateDecision;
use atrium_core::redaction::{RedactionConfig, bound_text};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::types::Json;
use sqlx::{PgPool, Postgres, Row, Transaction};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::budgets::BudgetActor;
use crate::budgets::ai::estimate_and_reserve_run_in_tx;
use crate::budgets::boosts::active_boosts_in_tx;
use crate::budgets::gate::{GateOutcome, GateRequest};
use crate::queue::contention::Candidate;
use crate::queue::tx::{
    NewEvent, append_event_in_tx,
    apply_project_loop_transition_in_tx as queue_apply_loop_transition_in_tx,
    enqueue_admitted_run_task_in_tx, record_audit_in_tx,
    set_project_loop_state_in_tx as queue_set_project_loop_state_in_tx,
};
use crate::queue::{
    EnqueueRunTaskRequest, ProjectLoopRecord, ProjectLoopState, ProjectLoopTransitionOptions,
    QueueActor, QueueError, SetProjectLoopStateRequest, parse_task_kind,
};
use crate::supervisor::broker::{WakeReason, wake_supervisor};
use crate::supervisor::config::{MAX_DEPLOY_DRAIN_TIMEOUT_MS, SupervisorConfig};
use crate::supervisor::error::SupervisorError;
use crate::supervisor::gates::evaluate_loop_safety_gates_in_tx;
use crate::supervisor::model::{
    DeployDrainStatus, PlanDecision, PlanEntry, PlanSnapshot, PlanSummary, ProjectDrainCompletion,
    SupervisorQueueState, SupervisorStateSnapshot, TickOutcome,
};
use crate::supervisor::planner::{
    PlannerExclusion, PlannerInput, PlannerProject, PlannerTask, compute_plan,
};

/// Fixed advisory transaction lock key serialising supervisor publishers with deploy drain.
const SUPERVISOR_ADVISORY_LOCK_KEY: i64 = 7_301_041_091_701;
// PR reconciliation, automatic deployment and provider status checks run
// inside transactions without worker leases. Keep them off the common
// scheduler lock; a drain can start and report progress during provider I/O.
const AUTOMATIC_DELIVERY_LOCK_KEY: i64 = 7_301_041_091_703;
/// Highest command priority used for the first planned task; subsequent entries decrement.
// Reserve 1_000_000 for urgent policy-required commands (merge_run) so planner-scheduled
// run_task commands cannot starve merges.
const PLAN_PRIORITY_TOP: i32 = 999_999;
/// Maximum number of entries embedded in the bounded `supervisor.plan_published` event payload.
const EVENT_ENTRY_PREVIEW_LIMIT: usize = 8;

#[derive(Clone, Copy)]
pub(crate) enum DrainAction<'a> {
    Start {
        timeout_ms: Option<u32>,
        reason: Option<&'a str>,
    },
    Resume,
    Evaluate,
}

#[derive(Debug, Clone)]
struct StateRow {
    rotation_offset: i32,
    plan_sequence: i64,
    queue_state: SupervisorQueueState,
    deploy_draining: bool,
    deploy_drain_revision: u64,
    deploy_drain_started_at: Option<OffsetDateTime>,
    deploy_drain_timeout_ms: Option<u32>,
    deploy_drain_reason: Option<String>,
    deploy_drain_started_by: Option<Uuid>,
    deploy_drain_drained_at: Option<OffsetDateTime>,
    deploy_drain_timed_out_at: Option<OffsetDateTime>,
    deploy_drain_resumed_at: Option<OffsetDateTime>,
    last_tick_at: Option<OffsetDateTime>,
    updated_at: OffsetDateTime,
}

impl StateRow {
    fn drain_deadline_elapsed(&self, now: OffsetDateTime) -> bool {
        self.deploy_draining
            && self.deploy_drain_drained_at.is_none()
            && self
                .deploy_drain_started_at
                .zip(self.deploy_drain_timeout_ms)
                .is_some_and(|(start, ms)| now >= start + Duration::milliseconds(i64::from(ms)))
    }
}

#[derive(Debug, Clone)]
struct ReadyTaskRow {
    task_id: Uuid,
    project_id: Uuid,
    team_id: Option<Uuid>,
    role_key: Option<String>,
    priority: i32,
    created_at: OffsetDateTime,
    kind: TaskKind,
}

#[derive(Debug, Clone, Default)]
struct ProjectAgentCapacity {
    total_capacity: u32,
    total_in_flight: u32,
    role_capacities: BTreeMap<(Option<Uuid>, String), u32>,
    role_in_flight: BTreeMap<(Option<Uuid>, String), u32>,
}

#[derive(Debug, Clone)]
struct PlannerProjectRow {
    project_id: Uuid,
    loop_state: ProjectLoopState,
    base_capacity: u32,
    boosts: Vec<BoostSnapshot>,
    team_boosts: BTreeMap<Uuid, Vec<BoostSnapshot>>,
    team_in_flight: BTreeMap<Uuid, u32>,
}

/// PostgreSQL-backed supervisor service.
#[derive(Debug, Clone)]
pub struct SupervisorService {
    pool: PgPool,
    config: SupervisorConfig,
    artifacts: Option<crate::artifacts::ArtifactStore>,
    clock: Option<std::sync::Arc<dyn crate::auth::Clock>>,
}

impl SupervisorService {
    /// Creates a service with default supervisor configuration.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self::with_config(pool, SupervisorConfig::default())
    }

    /// Creates a service with explicit configuration.
    #[must_use]
    pub fn with_config(pool: PgPool, config: SupervisorConfig) -> Self {
        Self {
            pool,
            config,
            artifacts: None,
            clock: None,
        }
    }

    /// Recheck retention at publication in a running server. Standalone
    /// ticks without a clock use their explicit timestamp throughout.
    #[must_use]
    pub fn with_clock(mut self, clock: std::sync::Arc<dyn crate::auth::Clock>) -> Self {
        self.clock = Some(clock);
        self
    }

    fn current(&self, now: OffsetDateTime) -> OffsetDateTime {
        self.clock
            .as_ref()
            .map_or(now, |clock| now.max(clock.now()))
    }

    /// Validate Capture sources and Design handoffs in the server's artifact store.
    #[must_use]
    pub fn with_artifact_store(mut self, store: &crate::artifacts::ArtifactStore) -> Self {
        self.artifacts = Some(store.clone());
        self
    }

    /// Returns the underlying PostgreSQL pool.
    #[must_use]
    pub const fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Returns the active supervisor configuration.
    #[must_use]
    pub const fn config(&self) -> &SupervisorConfig {
        &self.config
    }

    /// Runs only the deterministic long-waiting Ready check for every active project at an
    /// explicit `now`, maintaining incident rows inside one transaction. It never enqueues work
    /// or mutates tasks/runs/commands.
    ///
    /// # Errors
    ///
    /// Returns storage or malformed-row errors.
    pub async fn check_ready_wait(&self, now: OffsetDateTime) -> Result<usize, SupervisorError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(crate::supervisor::ready_wait::SUPERVISOR_READY_WAIT_LOCK_KEY)
            .execute(tx.as_mut())
            .await?;
        let changed = crate::supervisor::ready_wait::check_all_in_tx(
            &mut tx,
            now,
            &self.config,
            super::ready_wait::Proof::Inspect(self.artifacts.as_ref()),
        )
        .await?;
        tx.commit().await?;
        Ok(changed)
    }

    /// Reads the live long-waiting Ready diagnostics for one project at an explicit `now`,
    /// returning the current explanation/recommendation plus persisted incident history.
    ///
    /// This read path (used by the diagnostics GET endpoint) is read-only: it never reconciles,
    /// inserts, updates or resolves incident rows, never appends events/audit rows, and never
    /// enqueues or modifies queue/task work.
    ///
    /// # Errors
    ///
    /// Returns not-found, storage or malformed-row errors.
    pub async fn project_ready_wait(
        &self,
        project_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<atrium_contracts::supervisor::ReadyWaitView, SupervisorError> {
        let mut tx = self.pool.begin().await?;
        // The selection, held count and incident history describe the same point in time,
        // even when a manager changes the selection during this read.
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(tx.as_mut())
            .await?;
        let view = crate::supervisor::ready_wait::read_project_in_tx(
            &mut tx,
            project_id,
            now,
            &self.config,
            self.artifacts.as_ref(),
        )
        .await?;
        tx.commit().await?;
        Ok(view)
    }

    /// Runs one deterministic supervisor tick with an explicit server time.
    ///
    /// The tick acquires a durable transaction-scoped advisory lock and row lock on
    /// `supervisor_state`, computes the fair-share plan, runs the budget gate and enqueues /
    /// reconciles commands, persists an immutable plan snapshot when the canonical plan changed,
    /// completes project/deploy drain transitions and commits everything atomically.
    ///
    /// # Errors
    ///
    /// Returns validation, storage, queue or budget integration errors.
    pub async fn tick(&self, now: OffsetDateTime) -> Result<TickOutcome, SupervisorError> {
        // The serialized tick owns the planner, Design dispatch and budget
        // futures. Keep their combined state off each caller's task stack.
        // The entire failed plan is still private to its transaction. Replan
        // once so another project can use the slot freed by missing evidence.
        for _ in 0..2 {
            if let Some(tick) = Box::pin(self.tick_inner(self.current(now))).await? {
                return Ok(tick);
            }
        }
        Err(SupervisorError::Conflict(
            "Task evidence changed while publishing the plan.",
        ))
    }

    #[allow(clippy::too_many_lines)]
    async fn tick_inner(
        &self,
        now: OffsetDateTime,
    ) -> Result<Option<TickOutcome>, SupervisorError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(SUPERVISOR_ADVISORY_LOCK_KEY)
            .execute(tx.as_mut())
            .await?;
        let mut state = ensure_and_lock_state_in_tx(&mut tx, now).await?;

        // Apply per-project working-hours gating before planning so paused/resumed loops shape
        // this tick's fair-share plan, then run the deterministic autonomy scheduler (due
        // sessions/start/stop/report/proposals) in the same serialized transaction.
        crate::schedule::apply_schedules_in_tx(&mut tx, now).await?;
        pause_finished_selections_in_tx(&mut tx, now).await?;
        crate::autonomy::apply_autonomy_in_tx(&mut tx, now)
            .await
            .map_err(|_| SupervisorError::Internal("autonomy scheduler tick failed"))?;
        // Evaluate deterministic loop safety gates (deadline, budget, repeated task-attributable
        // failures) before building the plan so a stopped loop cannot be scheduled in the same
        // tick. Each stop is a conditional update guarded by the observed loop revision; a
        // concurrent human action wins and is never overwritten.
        let gate_stops =
            evaluate_loop_safety_gates_in_tx(&mut tx, now, self.config.max_consecutive_failures)
                .await?;
        for stop in gate_stops {
            match super::service::apply_project_loop_transition_in_tx(
                &mut tx,
                stop.project_id,
                ProjectLoopState::Stopped,
                Some(stop.revision),
                None,
                now,
                &ProjectLoopTransitionOptions {
                    selection: crate::queue::model::LoopSelection::Preserve,
                    stop_reason: Some(stop.reason),
                    stop_detail: Some(stop.detail),
                    deadline_at: None,
                },
            )
            .await
            {
                // A concurrent human/writer conflict wins; never overwrite it.
                Ok(_) | Err(SupervisorError::Queue(QueueError::RevisionConflict { .. })) => {}
                Err(error) => return Err(error),
            }
        }

        if !state.deploy_draining {
            crate::queue::dependencies::defer_waiting_estimates(&mut tx, None, now).await?;
        }
        advance_generating_studies_in_tx(&mut tx, now, self.config.agent_timeout_ms).await?;
        let mut funded = crate::design::generation::dispatch_pending_generation_jobs_in_tx(
            &mut tx,
            self.artifacts.as_ref(),
            now,
            self.config.heartbeat_threshold(now),
            &self.config.expected_platform,
            state.deploy_draining,
        )
        .await?;

        let worker_snapshot =
            load_worker_capacity_in_tx(&mut tx, self.config.heartbeat_threshold(now)).await?;
        let pool_capacity = worker_snapshot.capacity;

        let mut projects =
            load_planner_projects_in_tx(&mut tx, now, &self.config, pool_capacity).await?;
        let active_project_ids: Vec<Uuid> =
            projects.iter().map(|project| project.project_id).collect();
        crate::design::handoff::reconcile(
            &mut tx,
            &active_project_ids,
            self.artifacts.as_ref(),
            now,
        )
        .await?;
        let ReadySnapshot {
            ready_tasks,
            guards,
            in_flight_by_project,
            in_flight_by_team,
            existing_commands,
            mut deferred,
            idle_commands,
        } = load_ready_snapshot_locked_in_tx(
            &mut tx,
            &active_project_ids,
            self.artifacts.as_ref(),
            now,
        )
        .await?;
        let agent_capacity_by_project = load_project_agent_capacity_in_tx(
            &mut tx,
            &active_project_ids,
            now,
            &ready_tasks,
            &idle_commands,
        )
        .await?;
        for project in &mut projects {
            project.team_in_flight = in_flight_by_team
                .iter()
                .filter_map(|((project_id, team_id), active)| {
                    (*project_id == project.project_id && *active > 0)
                        .then_some((*team_id, *active))
                })
                .collect();
        }
        let ready_by_id: BTreeMap<Uuid, &ReadyTaskRow> = ready_tasks
            .iter()
            .map(|task| (task.task_id, task))
            .collect();

        // Run the pure planner iteratively with transactional P3-04 budget gates until every
        // scheduled task is allowed or excluded (wait/block). Recomputing from the original
        // rotation lets budget-waited slots be reallocated deterministically.
        let now_ms = unix_millis(now);
        let exclusion_reason_for = |task_id: &Uuid,
                                    exclusions: &BTreeMap<Uuid, (PlannerExclusion, String)>|
         -> Option<(PlannerExclusion, Option<String>)> {
            exclusions
                .get(task_id)
                .map(|(kind, reason)| (*kind, Some(reason.clone())))
        };
        let mut exclusions: BTreeMap<Uuid, (PlannerExclusion, String)> = BTreeMap::new();
        let mut allowed: BTreeSet<Uuid> = BTreeSet::new();
        let mut budget_transitions = 0_usize;
        let max_iterations = ready_tasks.len().saturating_add(2);
        let mut iteration = 0_usize;
        let mut plan = loop {
            let planner_projects: Vec<PlannerProject> = projects
                .iter()
                .map(|project| {
                    let agent_capacity = agent_capacity_by_project.get(&project.project_id);
                    PlannerProject {
                        project_id: project.project_id,
                        loop_state: project.loop_state,
                        base_capacity: project.base_capacity,
                        boosts: project.boosts.clone(),
                        team_boosts: project.team_boosts.clone(),
                        team_in_flight: project.team_in_flight.clone(),
                        agent_total_capacity: agent_capacity
                            .map_or(0, |capacity| capacity.total_capacity),
                        agent_total_in_flight: agent_capacity
                            .map_or(0, |capacity| capacity.total_in_flight),
                        role_capacities: agent_capacity.map_or_else(BTreeMap::new, |capacity| {
                            capacity.role_capacities.clone()
                        }),
                        role_in_flight: agent_capacity
                            .map_or_else(BTreeMap::new, |capacity| capacity.role_in_flight.clone()),
                    }
                })
                .collect();
            let planner_tasks: Vec<PlannerTask> = ready_tasks
                .iter()
                .filter(|task| !deferred.contains(&task.task_id))
                .map(|task| {
                    let exclusion = exclusion_reason_for(&task.task_id, &exclusions);
                    PlannerTask {
                        task_id: task.task_id,
                        project_id: task.project_id,
                        team_id: task.team_id,
                        role_key: task.role_key.clone(),
                        priority: task.priority,
                        created_at: task.created_at,
                        kind: task.kind,
                        existing_command_id: existing_commands.get(&task.task_id).copied(),
                        exclusion: exclusion.as_ref().map(|(kind, _)| *kind),
                        exclusion_reason: exclusion.and_then(|(_, reason)| reason),
                    }
                })
                .collect();
            let input = PlannerInput {
                now_unix_millis: now_ms,
                pool_capacity,
                rotation_offset: state.rotation_offset,
                deploy_draining: state.deploy_draining,
                projects: planner_projects,
                tasks: planner_tasks,
                in_flight_by_project: in_flight_by_project.clone(),
            };
            let computed = compute_plan(&input);
            let scheduled: Vec<Uuid> = computed
                .entries
                .iter()
                .filter(|entry| entry.decision == PlanDecision::Scheduled)
                .map(|entry| entry.task_id)
                .collect();
            let mut newly_denied = false;
            for task_id in scheduled {
                if exclusions.contains_key(&task_id) || allowed.contains(&task_id) {
                    continue;
                }
                let Some(task) = ready_by_id.get(&task_id) else {
                    continue;
                };
                let request = GateRequest::new(task.project_id, now)
                    .with_task(task_id)
                    .with_actor(BudgetActor::system());
                // Expiry and repricing can also touch another reservation in
                // this project. A busy row is neither a denial nor a wait.
                let mut candidate = Candidate::begin(&mut tx).await?;
                let result = estimate_and_reserve_run_in_tx(&mut candidate.tx, &request)
                    .await
                    .map_err(QueueError::from);
                let Some((outcome, _estimate)) = candidate.finish(result).await? else {
                    deferred.insert(task_id);
                    newly_denied = true;
                    continue;
                };
                if outcome.wait_started || outcome.wait_cleared || outcome.task_blocked {
                    budget_transitions = budget_transitions.saturating_add(1);
                }
                match outcome.decision() {
                    BudgetGateDecision::Allow => {
                        allowed.insert(task_id);
                    }
                    BudgetGateDecision::Wait => {
                        exclusions.insert(
                            task_id,
                            (
                                PlannerExclusion::BudgetWait,
                                budget_reason("budget_wait", &outcome),
                            ),
                        );
                        newly_denied = true;
                    }
                    BudgetGateDecision::Block => {
                        exclusions.insert(
                            task_id,
                            (
                                PlannerExclusion::BudgetBlocked,
                                budget_reason("budget_blocked", &outcome),
                            ),
                        );
                        newly_denied = true;
                    }
                }
            }
            iteration = iteration.saturating_add(1);
            if !newly_denied || iteration >= max_iterations {
                break computed;
            }
        };

        // Ensure one active queued run_task command per scheduled task in plan order. Reuse
        // commands P2-06 hooks/endpoints already enqueued; the shared queue helper/constraints keep
        // this idempotent under concurrent hooks.
        let mut enqueued_command_ids: Vec<Uuid> = Vec::new();
        let mut entries: Vec<PlanEntry> = plan.entries.clone();
        for entry in &mut entries {
            if entry.decision != PlanDecision::Scheduled {
                continue;
            }
            if let Some(command_id) = entry.command_id {
                let still_queued: Option<String> = sqlx::query_scalar(
                    "SELECT status FROM worker_commands WHERE id = $1 FOR UPDATE",
                )
                .bind(command_id)
                .fetch_optional(tx.as_mut())
                .await?;
                if still_queued.as_deref() == Some("queued") {
                    continue;
                }
            }
            match enqueue_admitted_run_task_in_tx(
                &mut tx,
                &EnqueueRunTaskRequest {
                    task_id: entry.task_id,
                    idempotency_key: None,
                    payload: json!({}),
                    priority: None,
                    actor: QueueActor::System,
                    now,
                },
            )
            .await
            {
                Ok(outcome) => {
                    let replayed = outcome.replayed;
                    entry.command_id = Some(outcome.command.id);
                    if !replayed && !enqueued_command_ids.contains(&outcome.command.id) {
                        enqueued_command_ids.push(outcome.command.id);
                    }
                }
                Err(QueueError::Conflict(_)) => {
                    let active_id: Option<Uuid> = sqlx::query_scalar(
                        "SELECT id FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
                         AND status IN ('queued', 'claimed', 'running') ORDER BY id LIMIT 1",
                    )
                    .bind(entry.task_id)
                    .fetch_optional(tx.as_mut())
                    .await?;
                    if let Some(command_id) = active_id {
                        entry.command_id = Some(command_id);
                    } else {
                        // The task is no longer Ready (cancelled/blocked/claimed concurrently).
                        // Drop it from scheduled decisions and let the next durable tick replan.
                        entry.decision = PlanDecision::NoCapacity;
                        "task_state_changed".clone_into(&mut entry.reason);
                        entry.command_id = None;
                    }
                }
                Err(error) => return Err(SupervisorError::Queue(error)),
            }
        }

        // Cancel queued commands for tasks waiting on budget or blocked by the budget gate.
        let blocked_wait_tasks: Vec<Uuid> = entries
            .iter()
            .filter(|entry| {
                matches!(
                    entry.decision,
                    PlanDecision::BudgetWait | PlanDecision::BudgetBlocked
                )
            })
            .map(|entry| entry.task_id)
            .collect();
        let cancelled_commands = cancel_queued_commands_for_tasks_in_tx(
            &mut tx,
            &blocked_wait_tasks,
            now,
            "budget_gate",
        )
        .await?;

        // Keep planned entries in final order; reset command ids that disappeared above.
        plan.entries = entries;
        plan.scheduled_new.clear();
        plan.scheduled_existing.clear();
        for entry in &plan.entries {
            if entry.decision == PlanDecision::Scheduled {
                if entry.reason == "existing_command" {
                    plan.scheduled_existing.push(entry.task_id);
                } else {
                    plan.scheduled_new.push(entry.task_id);
                }
            }
        }
        // plan.rotation_after comes from the allocation decision; if the final recomputation had a
        // task dropped above, keep the deterministic allocation rotation.
        let queue_state = if ready_tasks.is_empty()
            && deferred.is_empty()
            && in_flight_by_project
                .iter()
                .filter(|(project_id, _)| active_project_ids.contains(project_id))
                .all(|(_, active)| *active == 0)
        {
            SupervisorQueueState::Stopped
        } else {
            SupervisorQueueState::Running
        };
        let fingerprint = plan_fingerprint(
            plan.rotation_after,
            pool_capacity,
            queue_state,
            state.deploy_draining,
            &plan.entries,
        );

        let latest = load_latest_plan_row_in_tx(&mut tx).await?;
        // A competing claim can temporarily hide both the selected task and
        // every other Ready task in its project. Compare the same subset of
        // the last plan, so a lock alone cannot publish an intermediate plan
        // or renumber the queue. Real changes elsewhere still publish now.
        let should_publish = match latest {
            Some((prior, _)) if prior == fingerprint => false,
            Some((_, sequence)) if !deferred.is_empty() => {
                let mut prior = load_plan_snapshot_in_tx(&mut tx, sequence)
                    .await?
                    .ok_or(SupervisorError::CorruptRow)?;
                prior
                    .entries
                    .retain(|entry| !deferred.contains(&entry.task_id));
                plan_fingerprint(
                    prior.rotation_after,
                    prior.capacity,
                    prior.queue_state,
                    prior.deploy_draining,
                    &prior.entries,
                ) != fingerprint
            }
            _ => true,
        };
        let published_plan: Option<PlanSnapshot>;
        let mut plan_sequence = state.plan_sequence;
        let mut rotation_offset = state.rotation_offset;
        if should_publish {
            // Workers claim by priority, then creation time and id. Change
            // command order atomically with the immutable plan that owns it.
            let scheduled = plan
                .entries
                .iter()
                .filter(|entry| entry.decision == PlanDecision::Scheduled)
                .filter_map(|entry| entry.command_id);
            for (index, command_id) in scheduled.enumerate() {
                let priority = PLAN_PRIORITY_TOP
                    .saturating_sub(i32::try_from(index).unwrap_or(i32::MAX))
                    .clamp(-1_000_000, 1_000_000);
                sqlx::query(
                    "UPDATE worker_commands SET priority = $1, updated_at = $2 \
                     WHERE id = $3 AND status = 'queued' AND kind = 'run_task'",
                )
                .bind(priority)
                .bind(now)
                .bind(command_id)
                .execute(tx.as_mut())
                .await?;
            }
            let sequence = state.plan_sequence.saturating_add(1);
            let plan_id = Uuid::now_v7();
            let entry_count = i32::try_from(plan.entries.len())
                .map_err(|_| SupervisorError::Internal("plan entry count overflow"))?;
            let scheduled_count = i32::try_from(
                plan.entries
                    .iter()
                    .filter(|entry| entry.decision == PlanDecision::Scheduled)
                    .count(),
            )
            .map_err(|_| SupervisorError::Internal("plan scheduled count overflow"))?;
            let rotation_before_i32 = plan.rotation_before;
            let rotation_after_i32 = plan.rotation_after;
            let capacity_i32 = i32::try_from(pool_capacity).unwrap_or(i32::MAX);
            let in_flight_i32 = i32::try_from(plan.total_in_flight).unwrap_or(i32::MAX);
            sqlx::query(
                "INSERT INTO supervisor_plans \
                 (id, sequence, version, now_at, published_at, rotation_before, rotation_after, \
                  capacity, in_flight, queue_state, deploy_draining, entry_count, \
                  scheduled_count, fingerprint, created_at) \
                 VALUES ($1,$2,$2,$3,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$3)",
            )
            .bind(plan_id)
            .bind(sequence)
            .bind(now)
            .bind(rotation_before_i32)
            .bind(rotation_after_i32)
            .bind(capacity_i32)
            .bind(in_flight_i32)
            .bind(queue_state.as_str())
            .bind(state.deploy_draining)
            .bind(entry_count)
            .bind(scheduled_count)
            .bind(&fingerprint)
            .execute(tx.as_mut())
            .await?;
            for entry in &plan.entries {
                sqlx::query(
                    "INSERT INTO supervisor_plan_entries \
                     (plan_id, plan_sequence, position, project_id, task_id, command_id, decision, \
                      reason, score, priority, task_kind, project_loop_state, project_slots, \
                      project_active, project_cap, boost_slots, boost_active_slots, \
                      boost_active_count, rotation_before, rotation_after, created_at) \
                     VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21)",
                )
                .bind(plan_id)
                .bind(sequence)
                .bind(i32::try_from(entry.position).unwrap_or(i32::MAX))
                .bind(entry.project_id)
                .bind(entry.task_id)
                .bind(entry.command_id)
                .bind(entry.decision.as_str())
                .bind(&entry.reason)
                .bind(entry.score)
                .bind(entry.priority)
                .bind(&entry.task_kind)
                .bind(&entry.project_loop_state)
                .bind(i32::try_from(entry.project_slots).unwrap_or(i32::MAX))
                .bind(i32::try_from(entry.project_active).unwrap_or(i32::MAX))
                .bind(i32::try_from(entry.project_cap).unwrap_or(i32::MAX))
                .bind(i32::try_from(entry.boost_slots).unwrap_or(i32::MAX))
                .bind(i32::try_from(entry.boost_active_slots).unwrap_or(i32::MAX))
                .bind(i32::try_from(entry.boost_active_count).unwrap_or(i32::MAX))
                .bind(entry.rotation_before)
                .bind(entry.rotation_after)
                .bind(now)
                .execute(tx.as_mut())
                .await?;
            }
            sqlx::query(
                "UPDATE supervisor_state SET rotation_offset = $1, plan_sequence = $2, \
                 queue_state = $3, last_tick_at = $4, updated_at = $4 WHERE id = 1",
            )
            .bind(plan.rotation_after)
            .bind(sequence)
            .bind(queue_state.as_str())
            .bind(now)
            .execute(tx.as_mut())
            .await?;
            if queue_state != state.queue_state {
                let event_type = match queue_state {
                    SupervisorQueueState::Stopped => "supervisor.queue_stopped",
                    SupervisorQueueState::Running => "supervisor.queue_started",
                };
                let payload = json!({
                    "queue_state": queue_state.as_str(),
                    "previous_queue_state": state.queue_state.as_str(),
                    "plan_sequence": sequence,
                });
                append_global_event_in_tx(
                    &mut tx,
                    event_type,
                    payload.clone(),
                    u64::try_from(sequence).ok(),
                    now,
                )
                .await?;
                record_audit_in_tx(
                    &mut tx,
                    QueueActor::System,
                    event_type,
                    None,
                    "supervisor_plan",
                    plan_id,
                    payload,
                )
                .await?;
            }
            let summary_payload = plan_event_payload(
                plan_id,
                sequence,
                queue_state,
                state.deploy_draining,
                capacity_i32,
                in_flight_i32,
                rotation_before_i32,
                rotation_after_i32,
                entry_count,
                scheduled_count,
                &plan.entries,
            );
            append_global_event_in_tx(
                &mut tx,
                "supervisor.plan_published",
                summary_payload.clone(),
                u64::try_from(sequence).ok(),
                now,
            )
            .await?;
            record_audit_in_tx(
                &mut tx,
                QueueActor::System,
                "supervisor.plan_published",
                None,
                "supervisor_plan",
                plan_id,
                summary_payload,
            )
            .await?;
            state.plan_sequence = sequence;
            state.queue_state = queue_state;
            state.rotation_offset = plan.rotation_after;
            state.last_tick_at = Some(now);
            state.updated_at = now;
            plan_sequence = sequence;
            rotation_offset = plan.rotation_after;
            published_plan = Some(PlanSnapshot {
                id: plan_id,
                sequence,
                version: sequence,
                now,
                published_at: now,
                rotation_before: rotation_before_i32,
                rotation_after: rotation_after_i32,
                capacity: pool_capacity,
                in_flight: plan.total_in_flight,
                queue_state,
                deploy_draining: state.deploy_draining,
                entries: plan.entries.clone(),
                fingerprint: fingerprint.clone(),
            });
        } else {
            sqlx::query(
                "UPDATE supervisor_state SET last_tick_at = $1, updated_at = $1 WHERE id = 1",
            )
            .bind(now)
            .execute(tx.as_mut())
            .await?;
            state.last_tick_at = Some(now);
            state.updated_at = now;
            state.queue_state = queue_state;
            published_plan = None;
        }

        let drained_projects = evaluate_project_drains_in_tx(&mut tx, now).await?;
        let deploy_drain =
            evaluate_deploy_drain_in_tx(&mut tx, &mut state, now, QueueActor::System, &self.config)
                .await?;
        // Deterministic long-waiting Ready check: classifies legitimate waits/pauses without
        // alarms and maintains at most one durable incident per actionable project episode. It
        // only writes incident bookkeeping/events/audit and never enqueues or modifies work.
        crate::supervisor::ready_wait::check_all_in_tx(
            &mut tx,
            now,
            &self.config,
            super::ready_wait::Proof::Planned,
        )
        .await?;
        funded.extend(
            guards
                .into_iter()
                .filter_map(|(id, guard)| allowed.contains(&id).then_some(guard)),
        );
        if !crate::queue::evidence::Guard::all_available(&funded, || self.current(now)).await? {
            tx.rollback().await?;
            return Ok(None);
        }
        tx.commit().await?;

        let plan = match published_plan {
            Some(plan) => Some(plan),
            None => self.load_plan_by_sequence(plan_sequence).await?,
        };
        Ok(Some(TickOutcome {
            published: should_publish,
            plan,
            enqueued_command_ids,
            cancelled_commands,
            budget_transitions,
            rotation_offset,
            queue_state,
            drained_projects: drained_projects
                .into_iter()
                .map(|completion| completion.project_id)
                .collect(),
            deploy_drain,
        }))
    }

    /// Loads the latest immutable plan snapshot (if any).
    ///
    /// # Errors
    ///
    /// Returns storage or malformed-row errors.
    pub async fn latest_plan(&self) -> Result<Option<PlanSnapshot>, SupervisorError> {
        let mut tx = self.pool.begin().await?;
        let sequence: Option<i64> = sqlx::query_scalar(
            "SELECT sequence FROM supervisor_plans ORDER BY sequence DESC LIMIT 1",
        )
        .fetch_optional(tx.as_mut())
        .await?;
        let plan = match sequence {
            Some(sequence) => load_plan_snapshot_in_tx(&mut tx, sequence).await?,
            None => None,
        };
        tx.commit().await?;
        Ok(plan)
    }

    /// Loads a specific immutable plan snapshot by sequence.
    ///
    /// # Errors
    ///
    /// Returns storage or malformed-row errors.
    pub async fn plan_by_sequence(
        &self,
        sequence: i64,
    ) -> Result<Option<PlanSnapshot>, SupervisorError> {
        let mut tx = self.pool.begin().await?;
        let plan = load_plan_snapshot_in_tx(&mut tx, sequence).await?;
        tx.commit().await?;
        Ok(plan)
    }

    /// Internal helper loading a plan with its own connection (no extra public tx).
    async fn load_plan_by_sequence(
        &self,
        sequence: i64,
    ) -> Result<Option<PlanSnapshot>, SupervisorError> {
        if sequence <= 0 {
            return Ok(None);
        }
        self.plan_by_sequence(sequence).await
    }

    /// Lists recent plan summaries newest first (bounded by `limit`, max 200).
    ///
    /// # Errors
    ///
    /// Returns storage or malformed-row errors.
    pub async fn list_plans(&self, limit: u32) -> Result<Vec<PlanSummary>, SupervisorError> {
        let limit = i64::from(limit.clamp(1, 200));
        let rows = sqlx::query(
            "SELECT id, sequence, version, now_at, published_at, rotation_before, rotation_after, \
             capacity, in_flight, queue_state, deploy_draining, entry_count, scheduled_count, \
             fingerprint FROM supervisor_plans ORDER BY sequence DESC LIMIT $1",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        let mut plans = Vec::with_capacity(rows.len());
        for row in &rows {
            plans.push(map_plan_summary_row(row)?);
        }
        Ok(plans)
    }

    /// Loads the durable supervisor singleton state.
    ///
    /// # Errors
    ///
    /// Returns storage or malformed-row errors.
    pub async fn state_snapshot(&self) -> Result<SupervisorStateSnapshot, SupervisorError> {
        let mut tx = self.pool.begin().await?;
        let state = ensure_and_lock_state_read_in_tx(&mut tx).await?;
        tx.commit().await?;
        Ok(SupervisorStateSnapshot {
            rotation_offset: state.rotation_offset,
            plan_sequence: state.plan_sequence,
            queue_state: state.queue_state,
            deploy_draining: state.deploy_draining,
            deploy_drain_revision: state.deploy_drain_revision,
            last_tick_at: state.last_tick_at,
            updated_at: state.updated_at,
        })
    }

    /// Starts a deploy-wide drain (idempotent while already active).
    ///
    /// # Errors
    ///
    /// Returns validation/storage errors or a queue/wake-independent failure.
    pub async fn start_deploy_drain(
        &self,
        now: OffsetDateTime,
        timeout_ms: Option<u32>,
        reason: Option<&str>,
        actor_account_id: Option<Uuid>,
    ) -> Result<DeployDrainStatus, SupervisorError> {
        self.apply_drain_action(
            now,
            actor_account_id,
            DrainAction::Start { timeout_ms, reason },
        )
        .await
    }

    async fn apply_drain_action(
        &self,
        now: OffsetDateTime,
        actor_account_id: Option<Uuid>,
        action: DrainAction<'_>,
    ) -> Result<DeployDrainStatus, SupervisorError> {
        let mut tx = self.pool.begin().await?;
        let status = self
            .drain_action_in_tx(&mut tx, || now, actor_account_id, action, None)
            .await?;
        tx.commit().await?;
        if !matches!(action, DrainAction::Evaluate) {
            wake_supervisor(WakeReason::DeployDrain);
        }
        Ok(status)
    }

    // Ops keeps this transaction open until the original operator grant has
    // been rechecked, including after any wait for an audit write.
    pub(crate) async fn drain_action_in_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        clock: impl Fn() -> OffsetDateTime,
        actor_account_id: Option<Uuid>,
        action: DrainAction<'_>,
        expected_revision: Option<u64>,
    ) -> Result<DeployDrainStatus, SupervisorError> {
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(SUPERVISOR_ADVISORY_LOCK_KEY)
            .execute(tx.as_mut())
            .await?;
        let mut state = ensure_and_lock_state_in_tx(tx, clock()).await?;
        let now = clock();
        if expected_revision.is_some_and(|expected| expected != state.deploy_drain_revision) {
            return Err(SupervisorError::RevisionConflict {
                current: state.deploy_drain_revision,
            });
        }
        let actor = actor_account_id.map_or(QueueActor::System, QueueActor::User);
        match action {
            DrainAction::Start { timeout_ms, reason } => {
                self.start_drain_in_tx(tx, &mut state, now, timeout_ms, reason, actor_account_id)
                    .await?;
            }
            DrainAction::Resume => {
                Self::resume_drain_in_tx(tx, &mut state, now, actor).await?;
                return deploy_status_from_state(tx, &state, now, &self.config).await;
            }
            DrainAction::Evaluate => {}
        }
        evaluate_deploy_drain_in_tx(tx, &mut state, clock(), actor, &self.config).await
    }

    async fn start_drain_in_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        state: &mut StateRow,
        now: OffsetDateTime,
        timeout_ms: Option<u32>,
        reason: Option<&str>,
        actor_account_id: Option<Uuid>,
    ) -> Result<(), SupervisorError> {
        let timeout = match timeout_ms {
            Some(0) => {
                return Err(SupervisorError::Validation(
                    "Deploy drain timeout must be positive.",
                ));
            }
            Some(value) if value > MAX_DEPLOY_DRAIN_TIMEOUT_MS => {
                return Err(SupervisorError::Validation(
                    "Deploy drain timeout exceeds the maximum.",
                ));
            }
            Some(value) => value,
            None => self.config.deploy_drain_timeout_ms(),
        };
        let sanitized_reason = sanitize_reason(reason)?;
        let actor = actor_account_id.map_or(QueueActor::System, QueueActor::User);
        if !state.deploy_draining {
            let revision = state.deploy_drain_revision.saturating_add(1);
            sqlx::query(
                "UPDATE supervisor_state SET deploy_draining = true, deploy_drain_revision = $1, \
                 deploy_drain_started_at = $2, deploy_drain_timeout_ms = $3, \
                 deploy_drain_reason = $4, deploy_drain_started_by = $5, \
                 deploy_drain_drained_at = NULL, deploy_drain_timed_out_at = NULL, \
                 deploy_drain_resumed_at = NULL, deploy_drain_report = '{}'::jsonb, \
                 updated_at = $2 WHERE id = 1",
            )
            .bind(i64::try_from(revision).unwrap_or(i64::MAX))
            .bind(now)
            .bind(i32::try_from(timeout).unwrap_or(i32::MAX))
            .bind(&sanitized_reason)
            .bind(actor_account_id)
            .execute(tx.as_mut())
            .await?;
            state.deploy_draining = true;
            state.deploy_drain_revision = revision;
            state.deploy_drain_started_at = Some(now);
            state.deploy_drain_timeout_ms = Some(timeout);
            state.deploy_drain_reason = sanitized_reason;
            state.deploy_drain_started_by = actor_account_id;
            state.deploy_drain_drained_at = None;
            state.deploy_drain_timed_out_at = None;
            state.deploy_drain_resumed_at = None;
            state.updated_at = now;
            let mut payload = json!({
                "revision": revision,
                "timeout_ms": timeout,
                "active": true,
            });
            if let Some(reason) = state.deploy_drain_reason.as_deref()
                && let Some(object) = payload.as_object_mut()
            {
                object.insert("reason".to_owned(), Value::String(reason.to_owned()));
            }
            record_drain_transition_in_tx(
                tx,
                actor,
                "supervisor.deploy_drain_started",
                revision,
                now,
                payload,
            )
            .await?;
        }
        Ok(())
    }

    /// Resumes from deploy-wide drain (idempotent while already inactive) and wakes the scheduler.
    ///
    /// # Errors
    ///
    /// Returns storage or malformed-row errors.
    pub async fn resume_deploy_drain(
        &self,
        now: OffsetDateTime,
        actor_account_id: Option<Uuid>,
    ) -> Result<DeployDrainStatus, SupervisorError> {
        self.apply_drain_action(now, actor_account_id, DrainAction::Resume)
            .await
    }

    async fn resume_drain_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        state: &mut StateRow,
        now: OffsetDateTime,
        actor: QueueActor,
    ) -> Result<(), SupervisorError> {
        if state.deploy_draining {
            let revision = state.deploy_drain_revision.saturating_add(1);
            sqlx::query(
                "UPDATE supervisor_state SET deploy_draining = false, \
                 deploy_drain_revision = $1, deploy_drain_resumed_at = $2, updated_at = $2 \
                 WHERE id = 1",
            )
            .bind(i64::try_from(revision).unwrap_or(i64::MAX))
            .bind(now)
            .execute(tx.as_mut())
            .await?;
            state.deploy_draining = false;
            state.deploy_drain_revision = revision;
            state.deploy_drain_resumed_at = Some(now);
            state.updated_at = now;
            let payload = json!({
                "revision": revision,
                "active": false,
                "drained": state.deploy_drain_drained_at.is_some(),
                "timed_out": state.deploy_drain_timed_out_at.is_some(),
            });
            record_drain_transition_in_tx(
                tx,
                actor,
                "supervisor.deploy_drain_resumed",
                revision,
                now,
                payload,
            )
            .await?;
        }
        Ok(())
    }

    /// Evaluates deploy drain progress at an explicit `now`, persisting one-shot drained/timeout
    /// transitions and bounded report.
    ///
    /// # Errors
    ///
    /// Returns storage or malformed-row errors.
    pub async fn evaluate_deploy_drain(
        &self,
        now: OffsetDateTime,
    ) -> Result<DeployDrainStatus, SupervisorError> {
        self.apply_drain_action(now, None, DrainAction::Evaluate)
            .await
    }

    /// Returns the current deploy drain status without mutating state.
    ///
    /// # Errors
    ///
    /// Returns storage or malformed-row errors.
    pub async fn deploy_drain_status(
        &self,
        now: OffsetDateTime,
    ) -> Result<DeployDrainStatus, SupervisorError> {
        let mut tx = self.pool.begin().await?;
        let state = ensure_and_lock_state_read_in_tx(&mut tx).await?;
        let status = deploy_status_from_state(&mut tx, &state, now, &self.config).await?;
        tx.commit().await?;
        Ok(status)
    }

    /// Waits until deploy drain drains or its bounded timeout elapses.
    ///
    /// This helper is for deploy tooling; tests use [`SupervisorService::evaluate_deploy_drain`]
    /// with explicit clocks instead of sleeps.
    ///
    /// # Errors
    ///
    /// Returns storage or malformed-row errors.
    pub async fn wait_for_deploy_drain(
        &self,
        now: OffsetDateTime,
        timeout: std::time::Duration,
        poll: std::time::Duration,
    ) -> Result<DeployDrainStatus, SupervisorError> {
        let started = tokio::time::Instant::now();
        wait_for_drain(timeout, poll, || {
            let elapsed = i64::try_from(started.elapsed().as_millis()).unwrap_or(i64::MAX);
            self.evaluate_deploy_drain(now + Duration::milliseconds(elapsed))
        })
        .await
    }

    /// Transitions a project's persisted loop state and updates supervisor drain bookkeeping in a
    /// new transaction, then wakes the supervisor.
    ///
    /// # Errors
    ///
    /// Returns not-found, revision-conflict, archived-conflict or storage errors.
    pub async fn set_project_loop_state(
        &self,
        project_id: Uuid,
        target: ProjectLoopState,
        expected_revision: Option<u64>,
        actor_account_id: Option<Uuid>,
        now: OffsetDateTime,
    ) -> Result<ProjectLoopRecord, SupervisorError> {
        let mut tx = self.pool.begin().await?;
        let record = set_project_loop_state_in_tx(
            &mut tx,
            project_id,
            target,
            expected_revision,
            actor_account_id,
            now,
        )
        .await?;
        tx.commit().await?;
        wake_supervisor(WakeReason::LoopChanged);
        Ok(record)
    }

    /// Evaluates one project's draining loop immediately (explicit clock) and emits a one-shot
    /// completion event/audit row if active leases are zero.
    ///
    /// # Errors
    ///
    /// Returns storage or malformed-row errors.
    pub async fn evaluate_project_drain(
        &self,
        project_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Option<ProjectDrainCompletion>, SupervisorError> {
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query(
            "SELECT state, revision FROM project_loops WHERE project_id = $1 FOR UPDATE",
        )
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await?;
        let Some(row) = row else {
            return Err(SupervisorError::NotFound("project loop"));
        };
        let loop_state_raw: String = row.try_get("state")?;
        let revision_i64: i64 = row.try_get("revision")?;
        let revision = u64::try_from(revision_i64).unwrap_or(0);
        let completion = if loop_state_raw == ProjectLoopState::Draining.as_str() {
            evaluate_project_drain_in_tx(&mut tx, project_id, revision, now, QueueActor::System)
                .await?
        } else {
            sqlx::query("DELETE FROM supervisor_project_drains WHERE project_id = $1")
                .bind(project_id)
                .execute(tx.as_mut())
                .await?;
            None
        };
        tx.commit().await?;
        Ok(completion)
    }
}

/// Returns true when deploy-wide drain is currently active (read-only).
///
/// # Errors
///
/// Returns storage errors.
pub async fn deploy_drain_active(pool: &PgPool) -> Result<bool, SupervisorError> {
    let value: Option<bool> =
        sqlx::query_scalar("SELECT deploy_draining FROM supervisor_state WHERE id = 1")
            .fetch_optional(pool)
            .await?;
    Ok(value.unwrap_or(false))
}

/// Reads the deploy drain flag inside an existing transaction (missing singleton => false).
///
/// # Errors
///
/// Returns storage errors.
pub async fn deploy_draining_in_tx(
    tx: &mut Transaction<'_, Postgres>,
) -> Result<bool, sqlx::Error> {
    let value: Option<bool> =
        sqlx::query_scalar("SELECT deploy_draining FROM supervisor_state WHERE id = 1")
            .fetch_optional(tx.as_mut())
            .await?;
    Ok(value.unwrap_or(false))
}

/// Acquire shared ownership before the fresh state read. A concurrent drain
/// either observes this transaction or excludes it until the flag is visible.
/// A durable worker or observation lease uses the ordinary claim guard instead.
pub(crate) async fn begin_automatic_delivery_in_tx(
    tx: &mut Transaction<'_, Postgres>,
) -> Result<bool, sqlx::Error> {
    let acquired: bool = sqlx::query_scalar("SELECT pg_try_advisory_xact_lock_shared($1)")
        .bind(AUTOMATIC_DELIVERY_LOCK_KEY)
        .fetch_one(tx.as_mut())
        .await?;
    if !acquired {
        return Ok(false);
    }
    Ok(
        sqlx::query_scalar("SELECT NOT deploy_draining FROM supervisor_state WHERE id=1")
            .fetch_optional(tx.as_mut())
            .await?
            .unwrap_or(false),
    )
}

/// Transitions project loop state inside an existing transaction, manages one-shot drain
/// bookkeeping/events and returns the updated persisted loop row.
///
/// # Errors
///
/// Returns not-found, revision-conflict, archived-conflict, queue or storage errors.
pub async fn set_project_loop_state_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    target: ProjectLoopState,
    expected_revision: Option<u64>,
    actor_account_id: Option<Uuid>,
    now: OffsetDateTime,
) -> Result<ProjectLoopRecord, SupervisorError> {
    let record = queue_set_project_loop_state_in_tx(
        tx,
        &SetProjectLoopStateRequest {
            project_id,
            state: target,
            expected_revision,
            actor_account_id,
            now,
        },
    )
    .await?;
    sync_supervisor_project_drain_in_tx(
        tx,
        project_id,
        target,
        record.revision,
        actor_account_id,
        now,
    )
    .await?;
    Ok(record)
}

/// Transitions a project loop with optional stop/deadline metadata inside an existing
/// transaction, updates one-shot drain bookkeeping and returns the persisted row.
///
/// # Errors
///
/// Returns not-found, revision-conflict, queue or storage errors.
#[allow(clippy::too_many_arguments)]
pub async fn apply_project_loop_transition_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    target: ProjectLoopState,
    expected_revision: Option<u64>,
    actor_account_id: Option<Uuid>,
    now: OffsetDateTime,
    options: &ProjectLoopTransitionOptions,
) -> Result<ProjectLoopRecord, SupervisorError> {
    let record = queue_apply_loop_transition_in_tx(
        tx,
        project_id,
        target,
        expected_revision,
        actor_account_id,
        now,
        options,
    )
    .await?;
    sync_supervisor_project_drain_in_tx(
        tx,
        project_id,
        target,
        record.revision,
        actor_account_id,
        now,
    )
    .await?;
    Ok(record)
}

async fn sync_supervisor_project_drain_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    target: ProjectLoopState,
    revision: u64,
    actor_account_id: Option<Uuid>,
    now: OffsetDateTime,
) -> Result<(), SupervisorError> {
    let actor = actor_account_id.map_or(QueueActor::System, QueueActor::User);
    if target == ProjectLoopState::Draining {
        let active_leases = count_active_leases_in_tx(tx, Some(project_id), now).await?;
        sqlx::query(
            "INSERT INTO supervisor_project_drains \
             (project_id, draining_since, active_leases, updated_at) \
             VALUES ($1, $2, $3, $2) \
             ON CONFLICT (project_id) DO UPDATE SET \
                draining_since = $2, drained_at = NULL, active_leases = $3, updated_at = $2",
        )
        .bind(project_id)
        .bind(now)
        .bind(i32::try_from(active_leases).unwrap_or(i32::MAX))
        .execute(tx.as_mut())
        .await?;
        if active_leases == 0 {
            let _ = evaluate_project_drain_in_tx(tx, project_id, revision, now, actor).await?;
        }
    } else {
        sqlx::query("DELETE FROM supervisor_project_drains WHERE project_id = $1")
            .bind(project_id)
            .execute(tx.as_mut())
            .await?;
    }
    Ok(())
}

/// Transitions a project loop state in a new transaction and wakes the supervisor.
///
/// # Errors
///
/// Returns not-found, revision-conflict, archived-conflict or storage errors.
pub async fn set_project_loop_state(
    pool: &PgPool,
    project_id: Uuid,
    target: ProjectLoopState,
    expected_revision: Option<u64>,
    actor_account_id: Option<Uuid>,
    now: OffsetDateTime,
) -> Result<ProjectLoopRecord, SupervisorError> {
    let mut tx = pool.begin().await?;
    let record = set_project_loop_state_in_tx(
        &mut tx,
        project_id,
        target,
        expected_revision,
        actor_account_id,
        now,
    )
    .await?;
    tx.commit().await?;
    wake_supervisor(WakeReason::LoopChanged);
    Ok(record)
}

/// Cancels queued `run_task` commands for the given tasks (budget wait/block reconciliation),
/// emitting bounded audit/event rows once per cancelled command. Returns the number cancelled.
///
/// # Errors
///
/// Returns storage/event errors.
pub async fn cancel_queued_commands_for_tasks_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task_ids: &[Uuid],
    now: OffsetDateTime,
    reason: &str,
) -> Result<usize, SupervisorError> {
    if task_ids.is_empty() {
        return Ok(0);
    }
    let safe_reason = bound_text(
        &RedactionConfig::default().redact_text(reason.trim()),
        crate::supervisor::planner::MAX_REASON_CHARS,
    );
    let rows = sqlx::query(
        "SELECT id, project_id, task_id FROM worker_commands \
         WHERE task_id = ANY($1) AND kind = 'run_task' AND status = 'queued' \
           AND dependency_deferred_at IS NULL \
         ORDER BY id FOR UPDATE SKIP LOCKED",
    )
    .bind(task_ids)
    .fetch_all(tx.as_mut())
    .await?;
    let mut cancelled = 0_usize;
    for row in &rows {
        let command_id: Uuid = row.try_get("id")?;
        let project_id: Uuid = row.try_get("project_id")?;
        let task_id: Uuid = row.try_get("task_id")?;
        // The row is locked and still queued. Close any model pause and
        // release the unclaimed estimate together with the command.
        let mut candidate = Candidate::begin(tx).await?;
        let result = crate::queue::tx::cancel_command_with_reason_in_tx(
            &mut candidate.tx,
            command_id,
            atrium_core::EscalationSkipReason::BudgetInsufficient,
            QueueActor::System,
            now,
        )
        .await;
        if candidate.finish(result).await?.is_none() {
            continue;
        }
        cancelled = cancelled.saturating_add(1);
        let payload = json!({
            "command_id": command_id,
            "task_id": task_id,
            "kind": "run_task",
            "reason": safe_reason,
        });
        let event = NewEvent::new(
            "supervisor.command_cancelled",
            Some(project_id),
            QueueActor::System,
            payload.clone(),
            now,
        )
        .with_links(Some(task_id), None, None)
        .with_resource("worker_command", command_id.to_string(), None);
        append_event_in_tx(tx, &event).await?;
        record_audit_in_tx(
            tx,
            QueueActor::System,
            "supervisor.command_cancelled",
            Some(project_id),
            "worker_command",
            command_id,
            payload,
        )
        .await?;
    }
    Ok(cancelled)
}

/// Evaluates all draining project loops in a transaction, emitting one-shot `supervisor.project_drained`
/// events/audit rows and cleaning stale bookkeeping rows for active/paused loops.
///
/// # Errors
///
/// Returns storage/event errors.
pub async fn evaluate_project_drains_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    now: OffsetDateTime,
) -> Result<Vec<ProjectDrainCompletion>, SupervisorError> {
    // A routine scan must leave unrelated loop controls available. A writer
    // with either row can finish first: the next tick observes its committed
    // state, including stale drain bookkeeping left by a direct transition.
    let rows = sqlx::query(
        "SELECT pl.project_id, pl.state, pl.revision \
         FROM project_loops pl JOIN projects p ON p.id = pl.project_id \
         WHERE p.status = 'active' AND p.deleted_at IS NULL \
           AND (pl.state = 'draining' OR EXISTS ( \
             SELECT FROM supervisor_project_drains d WHERE d.project_id=pl.project_id)) \
         ORDER BY pl.project_id FOR SHARE OF p SKIP LOCKED FOR UPDATE OF pl SKIP LOCKED",
    )
    .fetch_all(tx.as_mut())
    .await?;
    let mut completions = Vec::new();
    for row in &rows {
        let project_id: Uuid = row.try_get("project_id")?;
        let state: String = row.try_get("state")?;
        let revision_i64: i64 = row.try_get("revision")?;
        let revision = u64::try_from(revision_i64).unwrap_or(0);
        if state == ProjectLoopState::Draining.as_str() {
            let active_leases = count_active_leases_in_tx(tx, Some(project_id), now).await?;
            let exists: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM supervisor_project_drains WHERE project_id = $1)",
            )
            .bind(project_id)
            .fetch_one(tx.as_mut())
            .await?;
            if exists {
                sqlx::query(
                    "UPDATE supervisor_project_drains SET active_leases = $2, updated_at = $3, \
                     drained_at = CASE WHEN $2::integer > 0 THEN NULL ELSE drained_at END \
                     WHERE project_id = $1",
                )
                .bind(project_id)
                .bind(i32::try_from(active_leases).unwrap_or(i32::MAX))
                .bind(now)
                .execute(tx.as_mut())
                .await?;
            } else {
                sqlx::query(
                    "INSERT INTO supervisor_project_drains \
                     (project_id, draining_since, active_leases, updated_at) \
                     VALUES ($1, $2, $3, $2) \
                     ON CONFLICT (project_id) DO NOTHING",
                )
                .bind(project_id)
                .bind(now)
                .bind(i32::try_from(active_leases).unwrap_or(i32::MAX))
                .execute(tx.as_mut())
                .await?;
            }
            if active_leases == 0
                && let Some(completion) =
                    evaluate_project_drain_in_tx(tx, project_id, revision, now, QueueActor::System)
                        .await?
            {
                completions.push(completion);
            }
        } else {
            sqlx::query("DELETE FROM supervisor_project_drains WHERE project_id = $1")
                .bind(project_id)
                .execute(tx.as_mut())
                .await?;
        }
    }
    Ok(completions)
}

async fn evaluate_project_drain_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    revision: u64,
    now: OffsetDateTime,
    actor: QueueActor,
) -> Result<Option<ProjectDrainCompletion>, SupervisorError> {
    let active_leases = count_active_leases_in_tx(tx, Some(project_id), now).await?;
    sqlx::query("UPDATE supervisor_project_drains SET active_leases = $2, updated_at = $3 WHERE project_id = $1")
        .bind(project_id)
        .bind(i32::try_from(active_leases).unwrap_or(i32::MAX))
        .bind(now)
        .execute(tx.as_mut())
        .await?;
    if active_leases > 0 {
        return Ok(None);
    }
    let marked: Option<Uuid> = sqlx::query_scalar(
        "UPDATE supervisor_project_drains SET drained_at = $2, updated_at = $2 \
         WHERE project_id = $1 AND drained_at IS NULL RETURNING project_id",
    )
    .bind(project_id)
    .bind(now)
    .fetch_optional(tx.as_mut())
    .await?;
    if marked.is_none() {
        return Ok(None);
    }
    emit_project_drained_once_in_tx(tx, project_id, revision, now, actor).await?;
    Ok(Some(ProjectDrainCompletion {
        project_id,
        revision,
        drained_at: now,
    }))
}

async fn emit_project_drained_once_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    revision: u64,
    now: OffsetDateTime,
    actor: QueueActor,
) -> Result<(), SupervisorError> {
    let payload = json!({
        "project_id": project_id,
        "loop_state": "draining",
        "revision": revision,
        "active_leases": 0,
    });
    let event = NewEvent::new(
        "supervisor.project_drained",
        Some(project_id),
        actor,
        payload.clone(),
        now,
    )
    .with_resource("project_loop", project_id.to_string(), Some(revision));
    append_event_in_tx(tx, &event).await?;
    record_audit_in_tx(
        tx,
        actor,
        "supervisor.project_drained",
        Some(project_id),
        "project_loop",
        project_id,
        payload,
    )
    .await?;
    Ok(())
}

pub(crate) async fn wait_for_drain<E, F: Future<Output = Result<DeployDrainStatus, E>>>(
    timeout: std::time::Duration,
    poll: std::time::Duration,
    mut evaluate: impl FnMut() -> F,
) -> Result<DeployDrainStatus, E> {
    let started = tokio::time::Instant::now();
    let poll = poll.max(std::time::Duration::from_millis(5));
    loop {
        let status = evaluate().await?;
        let remaining = timeout.saturating_sub(started.elapsed());
        if !status.active || status.drained || status.timed_out || remaining.is_zero() {
            return Ok(status);
        }
        tokio::time::sleep(poll.min(remaining)).await;
    }
}

async fn record_drain_transition_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    actor: QueueActor,
    action: &str,
    revision: u64,
    now: OffsetDateTime,
    payload: Value,
) -> Result<(), SupervisorError> {
    append_global_event_in_tx(tx, action, payload.clone(), Some(revision), now).await?;
    record_audit_in_tx(
        tx,
        actor,
        action,
        None,
        "supervisor_deploy_drain",
        deploy_transition_target_id(revision, now),
        payload,
    )
    .await?;
    Ok(())
}

async fn evaluate_deploy_drain_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    state: &mut StateRow,
    now: OffsetDateTime,
    actor: QueueActor,
    config: &SupervisorConfig,
) -> Result<DeployDrainStatus, SupervisorError> {
    let (active_leases, active_projects) = count_active_lease_summary_in_tx(tx, None, now).await?;
    let active_workers = load_worker_capacity_in_tx(tx, config.heartbeat_threshold(now))
        .await?
        .active;
    if state.deploy_draining {
        let mut changed = false;
        // A read may already have exposed a timeout. Record it before the
        // first completion observed after the deadline, even with zero leases.
        if state.deploy_drain_timed_out_at.is_none() && state.drain_deadline_elapsed(now) {
            sqlx::query(
                "UPDATE supervisor_state SET deploy_drain_timed_out_at = $1, updated_at = $1 \
                 WHERE id = 1",
            )
            .bind(now)
            .execute(tx.as_mut())
            .await?;
            state.deploy_drain_timed_out_at = Some(now);
            state.updated_at = now;
            changed = true;
            let payload = json!({
                "revision": state.deploy_drain_revision,
                "timeout_ms": state.deploy_drain_timeout_ms,
                "active_leases": active_leases,
                "timed_out_at": timestamp_millis(now),
            });
            record_drain_transition_in_tx(
                tx,
                actor,
                "supervisor.deploy_drain_timed_out",
                state.deploy_drain_revision,
                now,
                payload,
            )
            .await?;
        }
        if active_leases == 0
            && state.deploy_drain_drained_at.is_none()
            && sqlx::query_scalar::<_, bool>("SELECT pg_try_advisory_xact_lock($1)")
                .bind(AUTOMATIC_DELIVERY_LOCK_KEY)
                .fetch_one(tx.as_mut())
                .await?
        {
            sqlx::query(
                "UPDATE supervisor_state SET deploy_drain_drained_at = $1, updated_at = $1 \
                 WHERE id = 1",
            )
            .bind(now)
            .execute(tx.as_mut())
            .await?;
            state.deploy_drain_drained_at = Some(now);
            state.updated_at = now;
            changed = true;
            let payload = json!({
                "revision": state.deploy_drain_revision,
                "active_leases": 0,
                "drained_at": timestamp_millis(now),
            });
            record_drain_transition_in_tx(
                tx,
                actor,
                "supervisor.deploy_drain_drained",
                state.deploy_drain_revision,
                now,
                payload,
            )
            .await?;
        }
        let report = json!({
            "revision": state.deploy_drain_revision,
            "active_leases": active_leases,
            "active_projects": active_projects,
            "active_workers": active_workers,
            "drained": state.deploy_drain_drained_at.is_some(),
            "timed_out": state.deploy_drain_timed_out_at.is_some(),
        });
        if changed || state.deploy_drain_drained_at.is_some() || active_leases == 0 {
            sqlx::query(
                "UPDATE supervisor_state SET deploy_drain_report = $1, updated_at = $2 WHERE id = 1",
            )
            .bind(Json(report))
            .bind(now)
            .execute(tx.as_mut())
            .await?;
        }
    }
    Ok(deploy_status_from_counts(
        state,
        now,
        active_leases,
        active_projects,
        active_workers,
    ))
}

async fn deploy_status_from_state(
    tx: &mut Transaction<'_, Postgres>,
    state: &StateRow,
    now: OffsetDateTime,
    config: &SupervisorConfig,
) -> Result<DeployDrainStatus, SupervisorError> {
    let (active_leases, active_projects) = count_active_lease_summary_in_tx(tx, None, now).await?;
    let active_workers = load_worker_capacity_in_tx(tx, config.heartbeat_threshold(now))
        .await?
        .active;
    Ok(deploy_status_from_counts(
        state,
        now,
        active_leases,
        active_projects,
        active_workers,
    ))
}

fn deploy_status_from_counts(
    state: &StateRow,
    now: OffsetDateTime,
    active_leases: u64,
    active_projects: u64,
    active_workers: u64,
) -> DeployDrainStatus {
    let effective_timed_out =
        state.deploy_drain_timed_out_at.is_some() || state.drain_deadline_elapsed(now);
    DeployDrainStatus {
        active: state.deploy_draining,
        drained: state.deploy_drain_drained_at.is_some(),
        timed_out: effective_timed_out,
        revision: state.deploy_drain_revision,
        started_at: state.deploy_drain_started_at,
        drained_at: state.deploy_drain_drained_at,
        timed_out_at: state.deploy_drain_timed_out_at,
        resumed_at: state.deploy_drain_resumed_at,
        timeout_ms: state.deploy_drain_timeout_ms,
        reason: state.deploy_drain_reason.clone(),
        active_leases,
        active_projects,
        active_workers,
    }
}

async fn ensure_and_lock_state_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    now: OffsetDateTime,
) -> Result<StateRow, SupervisorError> {
    sqlx::query(
        "INSERT INTO supervisor_state (id, updated_at) VALUES (1, $1) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(now)
    .execute(tx.as_mut())
    .await?;
    let row = sqlx::query(
        "SELECT rotation_offset, plan_sequence, queue_state, deploy_draining, \
         deploy_drain_revision, deploy_drain_started_at, deploy_drain_timeout_ms, \
         deploy_drain_reason, deploy_drain_started_by, deploy_drain_drained_at, \
         deploy_drain_timed_out_at, deploy_drain_resumed_at, last_tick_at, updated_at \
         FROM supervisor_state WHERE id = 1 FOR UPDATE",
    )
    .fetch_one(tx.as_mut())
    .await?;
    map_state_row(&row)
}

async fn ensure_and_lock_state_read_in_tx(
    tx: &mut Transaction<'_, Postgres>,
) -> Result<StateRow, SupervisorError> {
    sqlx::query("INSERT INTO supervisor_state (id) VALUES (1) ON CONFLICT (id) DO NOTHING")
        .execute(tx.as_mut())
        .await?;
    let row = sqlx::query(
        "SELECT rotation_offset, plan_sequence, queue_state, deploy_draining, \
         deploy_drain_revision, deploy_drain_started_at, deploy_drain_timeout_ms, \
         deploy_drain_reason, deploy_drain_started_by, deploy_drain_drained_at, \
         deploy_drain_timed_out_at, deploy_drain_resumed_at, last_tick_at, updated_at \
         FROM supervisor_state WHERE id = 1",
    )
    .fetch_one(tx.as_mut())
    .await?;
    map_state_row(&row)
}

fn map_state_row(row: &sqlx::postgres::PgRow) -> Result<StateRow, SupervisorError> {
    let queue_raw: String = row.try_get("queue_state")?;
    let queue_state = SupervisorQueueState::parse(&queue_raw).ok_or(SupervisorError::CorruptRow)?;
    let revision_i64: i64 = row.try_get("deploy_drain_revision")?;
    let timeout_i32: Option<i32> = row.try_get("deploy_drain_timeout_ms")?;
    Ok(StateRow {
        rotation_offset: row.try_get("rotation_offset")?,
        plan_sequence: row.try_get("plan_sequence")?,
        queue_state,
        deploy_draining: row.try_get("deploy_draining")?,
        deploy_drain_revision: u64::try_from(revision_i64).unwrap_or(0),
        deploy_drain_started_at: row.try_get("deploy_drain_started_at")?,
        deploy_drain_timeout_ms: timeout_i32.and_then(|value| u32::try_from(value).ok()),
        deploy_drain_reason: row.try_get("deploy_drain_reason")?,
        deploy_drain_started_by: row.try_get("deploy_drain_started_by")?,
        deploy_drain_drained_at: row.try_get("deploy_drain_drained_at")?,
        deploy_drain_timed_out_at: row.try_get("deploy_drain_timed_out_at")?,
        deploy_drain_resumed_at: row.try_get("deploy_drain_resumed_at")?,
        last_tick_at: row.try_get("last_tick_at")?,
        updated_at: row.try_get("updated_at")?,
    })
}

struct WorkerCapacitySnapshot {
    active: u64,
    capacity: u32,
}

async fn load_worker_capacity_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    threshold: OffsetDateTime,
) -> Result<WorkerCapacitySnapshot, SupervisorError> {
    let (active, slots): (i64, i64) = sqlx::query_as(
        "SELECT count(*), COALESCE(sum(LEAST(capacity_slots,capacity_override)),0) \
         FROM workers WHERE revoked_at IS NULL \
         AND status IN ('idle', 'busy', 'degraded') \
         AND NOT EXISTS (SELECT FROM active_worker_updates u WHERE u.worker_id=workers.id) \
         AND last_heartbeat_at > $1",
    )
    .bind(threshold)
    .fetch_one(tx.as_mut())
    .await?;
    Ok(WorkerCapacitySnapshot {
        active: u64::try_from(active).unwrap_or(0),
        capacity: u32::try_from(slots.max(0)).unwrap_or(u32::MAX),
    })
}

async fn load_planner_projects_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    now: OffsetDateTime,
    config: &SupervisorConfig,
    pool_capacity: u32,
) -> Result<Vec<PlannerProjectRow>, SupervisorError> {
    let rows = sqlx::query(
        "SELECT p.id, p.settings, COALESCE(pl.state, 'active') AS loop_state \
         FROM projects p LEFT JOIN project_loops pl ON pl.project_id = p.id \
         WHERE p.status = 'active' AND p.deleted_at IS NULL ORDER BY p.id",
    )
    .fetch_all(tx.as_mut())
    .await?;
    let mut projects = Vec::with_capacity(rows.len());
    let fallback_base = config.base_project_capacity.unwrap_or(pool_capacity);
    for row in &rows {
        let project_id: Uuid = row.try_get("id")?;
        let settings: Json<Value> = row.try_get("settings")?;
        let loop_raw: String = row.try_get("loop_state")?;
        let loop_state = ProjectLoopState::parse(&loop_raw).unwrap_or(ProjectLoopState::Active);
        let base_capacity = project_base_capacity(&settings.0, fallback_base);
        let (records, _summary) = active_boosts_in_tx(tx, project_id, now).await?;
        let boosts: Vec<BoostSnapshot> = records
            .iter()
            .map(crate::budgets::boosts::BoostRecord::snapshot)
            .collect();
        let mut team_boosts: BTreeMap<Uuid, Vec<BoostSnapshot>> = BTreeMap::new();
        for record in &records {
            if let Some(team_id) = record.team_id {
                team_boosts
                    .entry(team_id)
                    .or_default()
                    .push(record.snapshot());
            }
        }
        projects.push(PlannerProjectRow {
            project_id,
            loop_state,
            base_capacity,
            boosts,
            team_boosts,
            team_in_flight: BTreeMap::new(),
        });
    }
    Ok(projects)
}

fn project_base_capacity(settings: &Value, fallback: u32) -> u32 {
    let configured = settings
        .get("supervisor_base_slots")
        .or_else(|| settings.get("max_concurrent_runs"))
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| *value > 0);
    configured.unwrap_or(fallback)
}

async fn pause_finished_selections_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    now: OffsetDateTime,
) -> Result<(), SupervisorError> {
    let rows: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT pl.project_id, pl.revision FROM project_loops pl \
         WHERE pl.state='active' AND ((pl.only_task_id IS NOT NULL AND NOT EXISTS ( \
             SELECT 1 FROM tasks t WHERE t.project_id=pl.project_id AND t.id=pl.only_task_id \
             AND t.deleted_at IS NULL AND t.kind='implementation' \
             AND COALESCE(t.role_key,'programmer') IN ('programmer','qa') \
             AND t.status IN ('ready','running','review'))) \
           OR (pl.only_generation_job_id IS NOT NULL AND NOT EXISTS ( \
             SELECT 1 FROM design_generation_jobs j WHERE j.project_id=pl.project_id \
             AND j.id=pl.only_generation_job_id AND ( \
                (j.state='queued' AND j.attempt=pl.generation_attempts_used) OR \
                (j.state='running' AND j.attempt::bigint=pl.generation_attempts_used::bigint+1))))) \
         ORDER BY pl.project_id FOR UPDATE OF pl SKIP LOCKED",
    )
    .fetch_all(tx.as_mut())
    .await?;
    for (project_id, revision) in rows {
        apply_project_loop_transition_in_tx(
            tx,
            project_id,
            ProjectLoopState::Paused,
            Some(
                u64::try_from(revision)
                    .map_err(|_| SupervisorError::Internal("invalid selection revision"))?,
            ),
            None,
            now,
            &ProjectLoopTransitionOptions::default(),
        )
        .await?;
    }
    Ok(())
}

struct ReadySnapshot {
    ready_tasks: Vec<ReadyTaskRow>,
    guards: BTreeMap<Uuid, crate::queue::evidence::Guard>,
    in_flight_by_project: BTreeMap<Uuid, u32>,
    in_flight_by_team: BTreeMap<(Uuid, Uuid), u32>,
    existing_commands: BTreeMap<Uuid, Uuid>,
    /// Tasks omitted due to lock contention during this tick.
    deferred: BTreeSet<Uuid>,
    idle_commands: Vec<Uuid>,
}

/// These commands cannot occupy a worker, team or agent on this tick. Count
/// actual leases even after a pause. A busy funded command still holds its
/// slot while its claim or cancellation is in progress.
async fn idle_commands_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    busy: &[Uuid],
    now: OffsetDateTime,
) -> Result<Vec<Uuid>, SupervisorError> {
    let binding = crate::design::generation::matches_attempt();
    let sql = format!(
        "SELECT c.id FROM worker_commands c
         LEFT JOIN projects p ON p.id=c.project_id
         LEFT JOIN project_loops l ON l.project_id=c.project_id
         WHERE c.status='queued' AND (
            p.status IS DISTINCT FROM 'active' OR p.deleted_at IS NOT NULL
            OR l.state<>'active' OR l.deadline_at<=$2
            OR (l.only_task_id IS NOT NULL AND (l.only_task_id IS DISTINCT FROM c.task_id
                OR c.kind NOT IN ('run_task','merge_run')))
            OR (l.only_generation_job_id IS NOT NULL AND NOT EXISTS (
                SELECT FROM design_generation_jobs j WHERE j.id=l.only_generation_job_id
                  AND j.project_id=l.project_id AND j.state='queued'
                  AND j.attempt=l.generation_attempts_used AND {binding}))
            OR EXISTS (SELECT FROM project_schedules ps WHERE ps.project_id=c.project_id AND ps.enabled
                       AND NOT atrium_schedule_open(ps.timezone,ps.windows,ps.manual_override_until,$2))
            OR c.dependency_deferred_at IS NOT NULL
            OR (c.kind IN ('run_task','merge_run') AND (
                EXISTS (SELECT FROM task_evidence_holds h WHERE h.task_id=c.task_id)
                OR EXISTS (SELECT FROM open_task_dependencies d WHERE d.task_id=c.task_id)
                OR EXISTS (SELECT FROM tasks t WHERE t.id=c.task_id AND t.pending_approver_id IS NOT NULL)))
            OR (c.task_id=ANY($1) AND c.kind='run_task' AND NOT EXISTS(SELECT FROM budget_reservations b
               WHERE b.project_id=c.project_id AND b.task_id=c.task_id AND b.run_id IS NULL
                 AND b.status='active' AND b.phase='run'
                 AND b.reservation_key LIKE 'run-estimate:' || c.task_id::text || ':rev:%'
                 AND (b.expires_at IS NULL OR b.expires_at>$2))))",
    );
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(busy)
        .bind(now)
        .fetch_all(tx.as_mut())
        .await?)
}

/// A claim locks the command before the task. A budget writer locks the
/// project before the task. Take only the rows we can acquire immediately,
/// in batches, and keep an occupied command distinct from an absent one.
async fn lock_ready_candidates(
    tx: &mut Transaction<'_, Postgres>,
    active_project_ids: &[Uuid],
) -> Result<(Vec<sqlx::postgres::PgRow>, Vec<Uuid>), SupervisorError> {
    let candidates: Vec<Uuid> = sqlx::query_scalar(
                "SELECT id FROM tasks \
                 WHERE status = 'ready' AND deleted_at IS NULL AND kind <> 'design_study' AND project_id = ANY($1) \
                   AND pending_approver_id IS NULL \
                   AND NOT EXISTS (SELECT FROM task_evidence_holds h WHERE h.task_id=tasks.id) \
                   AND NOT EXISTS (SELECT 1 FROM project_loops pl WHERE pl.project_id=tasks.project_id \
                       AND (pl.only_generation_job_id IS NOT NULL OR pl.only_task_id <> tasks.id)) \
                   AND NOT EXISTS (SELECT FROM open_task_dependencies d WHERE d.task_id=tasks.id) \
                 ORDER BY id",
            )
        .bind(active_project_ids)
        .fetch_all(tx.as_mut()).await?;
    if candidates.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let commands: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM worker_commands WHERE task_id=ANY($1) AND kind='run_task'
         AND status='queued' ORDER BY id FOR UPDATE SKIP LOCKED",
    )
    .bind(&candidates)
    .fetch_all(tx.as_mut())
    .await?;
    // Re-read the active command after attempting the locks. If a command
    // appeared or changed meanwhile it must wait for the next snapshot too.
    let rows = sqlx::query(
        "WITH available AS MATERIALIZED (
            SELECT p.id FROM projects p WHERE p.status='active' AND p.deleted_at IS NULL
             AND p.id=ANY($3) AND EXISTS(SELECT FROM tasks t WHERE t.id=ANY($1) AND t.project_id=p.id)
            ORDER BY p.id FOR NO KEY UPDATE OF p SKIP LOCKED
         ), locked_tasks AS MATERIALIZED (
         SELECT t.id,t.project_id,t.team_id,t.role_key,t.kind,t.priority,t.created_at,
                (t.design_handoff_id IS NOT NULL OR EXISTS(
                    SELECT FROM task_capture_inputs i WHERE i.task_id=t.id)) AS needs_evidence,
                CASE WHEN c.dependency_deferred_at IS NULL THEN c.id END AS command_id
         FROM tasks t JOIN available a ON a.id=t.project_id
         LEFT JOIN worker_commands c ON c.task_id=t.id AND c.kind='run_task'
              AND c.status IN ('queued','claimed','running')
         WHERE t.id=ANY($1) AND t.status='ready' AND t.deleted_at IS NULL AND t.pending_approver_id IS NULL
           AND (c.id IS NULL OR c.id=ANY($2))
           AND NOT EXISTS (SELECT FROM open_task_dependencies d WHERE d.task_id=t.id)
            AND NOT EXISTS (SELECT FROM task_evidence_holds h WHERE h.task_id=t.id)
         ORDER BY t.id FOR UPDATE OF t SKIP LOCKED
         )
         SELECT t.* FROM locked_tasks t
         WHERE NOT EXISTS (
             SELECT FROM budget_reservations b
             WHERE b.task_id=t.id AND b.status='active' AND b.phase='run' AND b.run_id IS NULL
               AND b.reservation_key LIKE 'run-estimate:' || t.id::text || ':rev:%'
               AND NOT EXISTS (SELECT FROM budget_reservations ready WHERE ready.id=b.id FOR UPDATE SKIP LOCKED))
         ORDER BY t.id")
        .bind(&candidates).bind(&commands).bind(active_project_ids).fetch_all(tx.as_mut()).await?;
    let mut busy: BTreeSet<_> = candidates.into_iter().collect();
    for row in &rows {
        busy.remove(&row.try_get::<Uuid, _>("id")?);
    }
    Ok((rows, busy.into_iter().collect()))
}

#[allow(clippy::too_many_lines)]
async fn load_ready_snapshot_locked_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    active_project_ids: &[Uuid],
    store: Option<&crate::artifacts::ArtifactStore>,
    now: OffsetDateTime,
) -> Result<ReadySnapshot, SupervisorError> {
    let (task_rows, mut busy) = lock_ready_candidates(tx, active_project_ids).await?;
    let mut ready_tasks = Vec::with_capacity(task_rows.len());
    let mut guards = BTreeMap::new();
    let mut existing_commands = BTreeMap::new();
    for row in task_rows {
        let task_id = row.try_get("id")?;
        if row.try_get::<bool, _>("needs_evidence")? {
            let task = crate::queue::load_task_in_tx(tx, task_id)
                .await?
                .ok_or(SupervisorError::CorruptRow)?;
            let mut candidate = Candidate::begin(tx).await?;
            let result =
                crate::queue::evidence::check(&mut candidate.tx, store, &task, None, now).await;
            let Some(evidence) = candidate.finish(result).await? else {
                busy.push(task_id);
                continue;
            };
            if evidence.reason().is_some() {
                continue;
            }
            if let Some(guard) = evidence.guard() {
                guards.insert(task_id, guard);
            }
        }
        if let Some(command) = row.try_get("command_id")? {
            existing_commands.insert(task_id, command);
        }
        ready_tasks.push(ReadyTaskRow {
            task_id,
            project_id: row.try_get("project_id")?,
            team_id: row.try_get("team_id")?,
            role_key: row.try_get("role_key")?,
            priority: row.try_get("priority")?,
            created_at: row.try_get("created_at")?,
            kind: parse_task_kind(row.try_get("kind")?).ok_or(SupervisorError::CorruptRow)?,
        });
    }
    let idle_commands = idle_commands_in_tx(tx, &busy, now).await?;
    let in_flight_rows = sqlx::query(
        "SELECT project_id, COUNT(*)::bigint AS active FROM ( \
                SELECT wc.id AS lane_id, wc.project_id \
                FROM worker_commands wc \
                  WHERE wc.status IN ('queued', 'claimed', 'running') \
                  AND NOT (wc.status='queued' AND wc.id=ANY($1)) \
                UNION ALL \
                SELECT r.id AS lane_id, t.project_id \
                FROM runs r JOIN tasks t ON t.id = r.task_id \
                WHERE r.status IN ('starting', 'running', 'waiting_for_approval') \
                  AND NOT EXISTS (SELECT FROM task_evidence_holds h WHERE h.task_id=r.task_id) \
                  AND NOT EXISTS ( \
                    SELECT 1 FROM worker_commands wc2 \
                    WHERE wc2.run_id = r.id AND wc2.status IN ('queued', 'claimed', 'running') \
                  ) \
             ) lanes GROUP BY project_id ORDER BY project_id",
    )
    .bind(&idle_commands)
    .fetch_all(tx.as_mut())
    .await?;
    let mut in_flight = BTreeMap::new();
    for row in &in_flight_rows {
        let project_id: Uuid = row.try_get("project_id")?;
        let active: i64 = row.try_get("active")?;
        let active = u32::try_from(active.max(0)).unwrap_or(u32::MAX);
        if active > 0 {
            in_flight.insert(project_id, active);
        }
    }
    let team_in_flight_rows = if active_project_ids.is_empty() {
        Vec::new()
    } else {
        sqlx::query(
            "SELECT t.project_id, t.team_id, COUNT(*)::bigint AS active FROM ( \
                    SELECT wc.id AS lane_id, wc.task_id \
                    FROM worker_commands wc \
                      WHERE wc.status IN ('queued', 'claimed', 'running') \
                      AND NOT (wc.status='queued' AND wc.id=ANY($2)) \
                    UNION ALL \
                    SELECT r.id AS lane_id, r.task_id \
                    FROM runs r \
                    WHERE r.status IN ('starting', 'running', 'waiting_for_approval') \
                      AND NOT EXISTS (SELECT FROM task_evidence_holds h WHERE h.task_id=r.task_id) \
                      AND NOT EXISTS ( \
                        SELECT 1 FROM worker_commands wc2 \
                        WHERE wc2.run_id = r.id AND wc2.status IN ('queued', 'claimed', 'running') \
                      ) \
                 ) lanes JOIN tasks t ON t.id = lanes.task_id \
                 WHERE t.team_id IS NOT NULL AND t.project_id = ANY($1) \
                   AND t.deleted_at IS NULL \
                 GROUP BY t.project_id, t.team_id ORDER BY t.project_id, t.team_id",
        )
        .bind(active_project_ids)
        .bind(&idle_commands)
        .fetch_all(tx.as_mut())
        .await?
    };
    let mut in_flight_by_team = BTreeMap::new();
    for row in &team_in_flight_rows {
        let project_id: Uuid = row.try_get("project_id")?;
        let team_id: Uuid = row.try_get("team_id")?;
        let active: i64 = row.try_get("active")?;
        let active = u32::try_from(active.max(0)).unwrap_or(u32::MAX);
        if active > 0 {
            in_flight_by_team.insert((project_id, team_id), active);
        }
    }
    Ok(ReadySnapshot {
        ready_tasks,
        guards,
        in_flight_by_project: in_flight,
        in_flight_by_team,
        existing_commands,
        deferred: busy.into_iter().collect(),
        idle_commands,
    })
}

/// Loads active permanent + temporary externalist agent capacity, role-scoped capacity and
/// active/queued work units for planner agent-capacity gating (mirrors queue claim assignment).
#[allow(clippy::too_many_lines)]
async fn load_project_agent_capacity_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    active_project_ids: &[Uuid],
    now: OffsetDateTime,
    ready_tasks: &[ReadyTaskRow],
    idle_commands: &[Uuid],
) -> Result<BTreeMap<Uuid, ProjectAgentCapacity>, SupervisorError> {
    let mut capacities: BTreeMap<Uuid, ProjectAgentCapacity> = active_project_ids
        .iter()
        .map(|project_id| (*project_id, ProjectAgentCapacity::default()))
        .collect();
    if active_project_ids.is_empty() {
        return Ok(capacities);
    }

    let mut agents: BTreeMap<Uuid, Vec<(Option<Uuid>, String)>> = BTreeMap::new();
    let permanent_rows = sqlx::query(
        "SELECT a.project_id, a.team_id, COALESCE(a.role_key, r.key) AS role_key \
         FROM agent_instances a LEFT JOIN roles r ON r.id = a.role_id \
         WHERE a.project_id = ANY($1) AND a.status = 'active' \
           AND COALESCE(a.role_key, r.key) IS NOT NULL",
    )
    .bind(active_project_ids)
    .fetch_all(tx.as_mut())
    .await?;
    for row in &permanent_rows {
        let project_id: Uuid = row.try_get("project_id")?;
        let team_id: Option<Uuid> = row.try_get("team_id")?;
        let role_key: String = row.try_get("role_key")?;
        let role_key = role_key.trim().to_owned();
        if !role_key.is_empty() {
            agents
                .entry(project_id)
                .or_default()
                .push((team_id, role_key));
        }
    }
    let temporary_rows = sqlx::query(
        "SELECT ta.project_id, b.team_id, ta.role_key \
         FROM temporary_agent_boost_agents ta \
         JOIN temporary_agent_boosts b ON b.id = ta.boost_id \
         WHERE ta.project_id = ANY($1) AND ta.status = 'active' AND b.status = 'active' \
           AND (b.mode = 'taskset' OR (b.expires_at IS NOT NULL AND b.expires_at > $2))",
    )
    .bind(active_project_ids)
    .bind(now)
    .fetch_all(tx.as_mut())
    .await?;
    for row in &temporary_rows {
        let project_id: Uuid = row.try_get("project_id")?;
        let team_id: Option<Uuid> = row.try_get("team_id")?;
        let role_key: String = row.try_get("role_key")?;
        let role_key = role_key.trim().to_owned();
        if !role_key.is_empty() {
            agents
                .entry(project_id)
                .or_default()
                .push((team_id, role_key));
        }
    }
    for (project_id, project_agents) in &agents {
        if let Some(capacity) = capacities.get_mut(project_id) {
            capacity.total_capacity = u32::try_from(project_agents.len()).unwrap_or(u32::MAX);
        }
    }

    let work_rows = sqlx::query(
        "WITH work AS ( \
             SELECT r.task_id FROM runs r \
             WHERE r.status IN ('starting', 'running', 'waiting_for_approval') \
               AND r.design_agent_released_at IS NULL \
             UNION \
             SELECT wc.task_id FROM worker_commands wc \
             WHERE wc.kind = 'run_task' AND wc.status IN ('queued', 'claimed', 'running') \
               AND NOT (wc.status='queued' AND wc.id=ANY($2)) \
         ) \
         SELECT t.project_id, t.team_id, t.role_key, COUNT(*)::bigint AS active \
         FROM work JOIN tasks t ON t.id = work.task_id AND t.deleted_at IS NULL \
         WHERE t.project_id = ANY($1) \
         GROUP BY 1, 2, 3",
    )
    .bind(active_project_ids)
    .bind(idle_commands)
    .fetch_all(tx.as_mut())
    .await?;
    let mut work: Vec<(Uuid, Option<Uuid>, String, u32)> = Vec::new();
    for row in &work_rows {
        let project_id: Uuid = row.try_get("project_id")?;
        let team_id: Option<Uuid> = row.try_get("team_id")?;
        let role_key: Option<String> = row.try_get("role_key")?;
        let active_raw: i64 = row.try_get("active")?;
        let active = u32::try_from(active_raw.max(0)).unwrap_or(u32::MAX);
        if let Some(capacity) = capacities.get_mut(&project_id) {
            capacity.total_in_flight = capacity.total_in_flight.saturating_add(active);
        }
        if let Some(role_key) = role_key
            .map(|role| role.trim().to_owned())
            .filter(|role| !role.is_empty())
        {
            work.push((project_id, team_id, role_key, active));
        }
    }

    let mut scopes: BTreeSet<(Uuid, Option<Uuid>, String)> = BTreeSet::new();
    for task in ready_tasks {
        if let Some(role_key) = task
            .role_key
            .as_deref()
            .map(str::trim)
            .filter(|role| !role.is_empty())
        {
            scopes.insert((task.project_id, task.team_id, role_key.to_owned()));
        }
    }
    for (project_id, team_id, role_key, _) in &work {
        scopes.insert((*project_id, *team_id, role_key.clone()));
    }
    for (project_id, team_id, role_key) in scopes {
        let Some(capacity) = capacities.get_mut(&project_id) else {
            continue;
        };
        let role_capacity = agents.get(&project_id).map_or(0_usize, |project_agents| {
            project_agents
                .iter()
                .filter(|(agent_team, agent_role)| {
                    agent_role == &role_key
                        && (team_id.is_none() || agent_team.is_none() || *agent_team == team_id)
                })
                .count()
        });
        let role_in_flight = work
            .iter()
            .filter(|(work_project, work_team, work_role, _)| {
                *work_project == project_id
                    && work_role == &role_key
                    && (team_id.is_none() || work_team.is_none() || *work_team == team_id)
            })
            .map(|(_, _, _, active)| *active)
            .fold(0_u32, u32::saturating_add);
        capacity.role_capacities.insert(
            (team_id, role_key.clone()),
            u32::try_from(role_capacity).unwrap_or(u32::MAX),
        );
        capacity
            .role_in_flight
            .insert((team_id, role_key), role_in_flight);
    }
    Ok(capacities)
}

fn budget_reason(prefix: &str, outcome: &GateOutcome) -> String {
    let primary = outcome
        .evaluation
        .violations
        .first()
        .map(|violation| violation.reason.as_str())
        .or_else(|| {
            outcome
                .evaluation
                .unknown_reasons
                .first()
                .map(|reason| reason.as_str())
        })
        .unwrap_or(match outcome.evaluation.decision {
            BudgetGateDecision::Allow => "allow",
            BudgetGateDecision::Wait => "wait",
            BudgetGateDecision::Block => "block",
        });
    format!("{prefix}:{primary}")
}

fn plan_fingerprint(
    rotation_after: i32,
    pool_capacity: u32,
    queue_state: SupervisorQueueState,
    deploy_draining: bool,
    entries: &[PlanEntry],
) -> String {
    let entry_values: Vec<Value> = entries
        .iter()
        .enumerate()
        .map(|(position, entry)| {
            let normalized_reason = if entry.decision == PlanDecision::Scheduled {
                "scheduled"
            } else {
                entry.reason.as_str()
            };
            json!({
                "position": position,
                "project_id": entry.project_id,
                "task_id": entry.task_id,
                "command_id": entry.command_id,
                "decision": entry.decision.as_str(),
                "reason": normalized_reason,
                "priority": entry.priority,
                "task_kind": entry.task_kind,
                "project_loop_state": entry.project_loop_state,
                "project_cap": entry.project_cap,
                "boost_slots": entry.boost_slots,
                "boost_active_slots": entry.boost_active_slots,
                "boost_active_count": entry.boost_active_count,
            })
        })
        .collect();
    let payload = json!({
        "pool_capacity": pool_capacity,
        "rotation_after": rotation_after,
        "queue_state": queue_state.as_str(),
        "deploy_draining": deploy_draining,
        "entries": entry_values,
    });
    let bytes = serde_json::to_vec(&payload).unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

async fn append_global_event_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    event_type: &str,
    payload: Value,
    revision: Option<u64>,
    now: OffsetDateTime,
) -> Result<(), SupervisorError> {
    let event = NewEvent::new(event_type, None, QueueActor::System, payload, now).with_resource(
        "supervisor_state",
        "supervisor_state:1",
        revision,
    );
    append_event_in_tx(tx, &event).await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn plan_event_payload(
    plan_id: Uuid,
    sequence: i64,
    queue_state: SupervisorQueueState,
    deploy_draining: bool,
    capacity: i32,
    in_flight: i32,
    rotation_before: i32,
    rotation_after: i32,
    entry_count: i32,
    scheduled_count: i32,
    entries: &[PlanEntry],
) -> Value {
    let mut decisions: BTreeMap<&str, u32> = BTreeMap::new();
    for entry in entries {
        let counter = decisions.entry(entry.decision.as_str()).or_insert(0);
        *counter = counter.saturating_add(1);
    }
    let preview: Vec<Value> = entries
        .iter()
        .take(EVENT_ENTRY_PREVIEW_LIMIT)
        .map(|entry| {
            json!({
                "position": entry.position,
                "project_id": entry.project_id,
                "task_id": entry.task_id,
                "decision": entry.decision.as_str(),
                "reason": entry.reason,
            })
        })
        .collect();
    json!({
        "plan_id": plan_id,
        "sequence": sequence,
        "version": sequence,
        "capacity": capacity,
        "in_flight": in_flight,
        "rotation_before": rotation_before,
        "rotation_after": rotation_after,
        "queue_state": queue_state.as_str(),
        "deploy_draining": deploy_draining,
        "entry_count": entry_count,
        "scheduled_count": scheduled_count,
        "decisions": decisions,
        "entries_preview": preview,
    })
}

async fn load_latest_plan_row_in_tx(
    tx: &mut Transaction<'_, Postgres>,
) -> Result<Option<(String, i64)>, SupervisorError> {
    let row = sqlx::query(
        "SELECT fingerprint, sequence FROM supervisor_plans ORDER BY sequence DESC LIMIT 1",
    )
    .fetch_optional(tx.as_mut())
    .await?;
    match row {
        Some(row) => Ok(Some((
            row.try_get("fingerprint")?,
            row.try_get("sequence")?,
        ))),
        None => Ok(None),
    }
}

async fn load_plan_snapshot_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    sequence: i64,
) -> Result<Option<PlanSnapshot>, SupervisorError> {
    let row = sqlx::query(
        "SELECT id, sequence, version, now_at, published_at, rotation_before, rotation_after, \
         capacity, in_flight, queue_state, deploy_draining, fingerprint \
         FROM supervisor_plans WHERE sequence = $1",
    )
    .bind(sequence)
    .fetch_optional(tx.as_mut())
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let plan_id: Uuid = row.try_get("id")?;
    let queue_raw: String = row.try_get("queue_state")?;
    let queue_state = SupervisorQueueState::parse(&queue_raw).ok_or(SupervisorError::CorruptRow)?;
    let capacity: i32 = row.try_get("capacity")?;
    let in_flight: i32 = row.try_get("in_flight")?;
    let entry_rows = sqlx::query(
        "SELECT position, project_id, task_id, command_id, decision, reason, score, priority, \
         task_kind, project_loop_state, project_slots, project_active, project_cap, boost_slots, \
         boost_active_slots, boost_active_count, rotation_before, rotation_after \
         FROM supervisor_plan_entries WHERE plan_id = $1 ORDER BY position ASC",
    )
    .bind(plan_id)
    .fetch_all(tx.as_mut())
    .await?;
    let mut entries = Vec::with_capacity(entry_rows.len());
    for entry_row in &entry_rows {
        let decision_raw: String = entry_row.try_get("decision")?;
        let decision = PlanDecision::parse(&decision_raw).ok_or(SupervisorError::CorruptRow)?;
        let position: i32 = entry_row.try_get("position")?;
        let project_slots: i32 = entry_row.try_get("project_slots")?;
        let project_active: i32 = entry_row.try_get("project_active")?;
        let project_cap: i32 = entry_row.try_get("project_cap")?;
        let boost_slots: i32 = entry_row.try_get("boost_slots")?;
        let boost_active_slots: i32 = entry_row.try_get("boost_active_slots")?;
        let boost_active_count: i32 = entry_row.try_get("boost_active_count")?;
        entries.push(PlanEntry {
            position: u32::try_from(position.max(0)).unwrap_or(0),
            project_id: entry_row.try_get("project_id")?,
            task_id: entry_row.try_get("task_id")?,
            command_id: entry_row.try_get("command_id")?,
            decision,
            reason: entry_row.try_get("reason")?,
            score: entry_row.try_get("score")?,
            priority: entry_row.try_get("priority")?,
            task_kind: entry_row.try_get("task_kind")?,
            project_loop_state: entry_row.try_get("project_loop_state")?,
            project_slots: u32::try_from(project_slots.max(0)).unwrap_or(0),
            project_active: u32::try_from(project_active.max(0)).unwrap_or(0),
            project_cap: u32::try_from(project_cap.max(0)).unwrap_or(0),
            boost_slots: u32::try_from(boost_slots.max(0)).unwrap_or(0),
            boost_active_slots: u32::try_from(boost_active_slots.max(0)).unwrap_or(0),
            boost_active_count: u32::try_from(boost_active_count.max(0)).unwrap_or(0),
            rotation_before: entry_row.try_get("rotation_before")?,
            rotation_after: entry_row.try_get("rotation_after")?,
        });
    }
    Ok(Some(PlanSnapshot {
        id: plan_id,
        sequence: row.try_get("sequence")?,
        version: row.try_get("version")?,
        now: row.try_get("now_at")?,
        published_at: row.try_get("published_at")?,
        rotation_before: row.try_get("rotation_before")?,
        rotation_after: row.try_get("rotation_after")?,
        capacity: u32::try_from(capacity.max(0)).unwrap_or(0),
        in_flight: u32::try_from(in_flight.max(0)).unwrap_or(0),
        queue_state,
        deploy_draining: row.try_get("deploy_draining")?,
        entries,
        fingerprint: row.try_get("fingerprint")?,
    }))
}

fn map_plan_summary_row(row: &sqlx::postgres::PgRow) -> Result<PlanSummary, SupervisorError> {
    let queue_raw: String = row.try_get("queue_state")?;
    let queue_state = SupervisorQueueState::parse(&queue_raw).ok_or(SupervisorError::CorruptRow)?;
    let capacity: i32 = row.try_get("capacity")?;
    let in_flight: i32 = row.try_get("in_flight")?;
    let entry_count: i32 = row.try_get("entry_count")?;
    let scheduled_count: i32 = row.try_get("scheduled_count")?;
    Ok(PlanSummary {
        id: row.try_get("id")?,
        sequence: row.try_get("sequence")?,
        version: row.try_get("version")?,
        now: row.try_get("now_at")?,
        published_at: row.try_get("published_at")?,
        rotation_before: row.try_get("rotation_before")?,
        rotation_after: row.try_get("rotation_after")?,
        capacity: u32::try_from(capacity.max(0)).unwrap_or(0),
        in_flight: u32::try_from(in_flight.max(0)).unwrap_or(0),
        queue_state,
        deploy_draining: row.try_get("deploy_draining")?,
        entry_count: u32::try_from(entry_count.max(0)).unwrap_or(0),
        scheduled_count: u32::try_from(scheduled_count.max(0)).unwrap_or(0),
        fingerprint: row.try_get("fingerprint")?,
    })
}

async fn count_active_leases_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Option<Uuid>,
    now: OffsetDateTime,
) -> Result<u64, SupervisorError> {
    let (leases, _) = count_active_lease_summary_in_tx(tx, project_id, now).await?;
    Ok(leases)
}

// Push observers use the database clock for both claiming and expiring
// their short poll leases. Command and Git workers use the server clock.
async fn count_active_lease_summary_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Option<Uuid>,
    now: OffsetDateTime,
) -> Result<(u64, u64), SupervisorError> {
    let row = sqlx::query(
        "SELECT count(*) AS active_leases, count(DISTINCT project_id) AS active_projects
         FROM (
             SELECT project_id FROM live_worker_leases($1,$2)
             UNION ALL
             SELECT project_id FROM environment_push_observations
              WHERE poll_id IS NOT NULL AND poll_until>clock_timestamp()
         ) live WHERE ($3::uuid IS NULL OR project_id=$3)",
    )
    .bind(now)
    .bind(crate::queue::DEFAULT_LEASE_TTL)
    .bind(project_id)
    .fetch_one(tx.as_mut())
    .await?;
    let active_leases: i64 = row.try_get("active_leases")?;
    let active_projects: i64 = row.try_get("active_projects")?;
    Ok((
        u64::try_from(active_leases.max(0)).unwrap_or(0),
        u64::try_from(active_projects.max(0)).unwrap_or(0),
    ))
}

fn sanitize_reason(reason: Option<&str>) -> Result<Option<String>, SupervisorError> {
    let Some(reason) = reason else {
        return Ok(None);
    };
    let trimmed = reason.trim();
    if trimmed.chars().count() > 1_000 {
        return Err(SupervisorError::Validation(
            "Deploy drain reason is too long.",
        ));
    }
    if trimmed.is_empty() {
        return Ok(None);
    }
    let redacted = RedactionConfig::default()
        .with_max_chars(500)
        .redact_text(trimmed);
    let bounded = bound_text(&redacted, 500);
    if bounded.trim().is_empty() {
        Ok(None)
    } else {
        Ok(Some(bounded))
    }
}

fn deploy_transition_target_id(revision: u64, now: OffsetDateTime) -> Uuid {
    // Deterministic non-secret audit target id for global deploy drain transitions.
    let mut hasher = Sha256::new();
    hasher.update(revision.to_be_bytes());
    hasher.update(unix_millis(now).to_be_bytes());
    let digest = hasher.finalize();
    let mut bytes = [0_u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    Uuid::from_bytes(bytes)
}

fn timestamp_millis(value: OffsetDateTime) -> i64 {
    unix_millis(value)
}

fn unix_millis(value: OffsetDateTime) -> i64 {
    i64::try_from(value.unix_timestamp_nanos() / 1_000_000).unwrap_or(i64::MAX)
}

/// Deterministic supervisor trigger for Design Studio studies in the `generating` state:
/// ensures each study has an active automatic generation render job/command without any task row.
async fn advance_generating_studies_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    now: OffsetDateTime,
    agent_timeout_ms: u64,
) -> Result<(), SupervisorError> {
    let study_ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM design_studies WHERE state = 'generating' \
         AND source_capture_id IS NULL AND task_id IS NULL \
         AND EXISTS (SELECT FROM projects p WHERE p.id=design_studies.project_id \
             AND p.status='active' AND p.deleted_at IS NULL) \
         AND NOT EXISTS (SELECT FROM project_schedules ps WHERE ps.project_id=design_studies.project_id \
             AND ps.enabled AND NOT atrium_schedule_open(ps.timezone,ps.windows,ps.manual_override_until,$1)) \
         AND NOT EXISTS (SELECT FROM project_loops pl WHERE pl.project_id=design_studies.project_id \
            AND (pl.state<>'active' OR pl.deadline_at <= $1 OR pl.only_task_id IS NOT NULL OR pl.only_generation_job_id IS NOT NULL)) \
         AND NOT EXISTS (SELECT FROM design_generation_jobs j WHERE j.study_id=design_studies.id \
            AND j.state IN ('queued','running')) \
         ORDER BY created_at ASC, id ASC LIMIT 50 FOR UPDATE SKIP LOCKED",
    )
    .bind(now)
    .fetch_all(tx.as_mut())
    .await?;
    for study_id in study_ids {
        let sql = format!(
            "SELECT {} FROM design_studies WHERE id = $1",
            crate::design::model::STUDY_SELECT
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(study_id)
            .fetch_optional(tx.as_mut())
            .await?;
        let Some(row) = row else {
            continue;
        };
        let study = crate::design::model::map_study_row(&row)
            .map_err(|_| SupervisorError::Internal("design study row decode failed"))?;
        crate::design::service::ensure_generation_in_tx(tx, &study, now, agent_timeout_ms)
            .await
            .map_err(|_| SupervisorError::Internal("design generation trigger failed"))?;
    }
    Ok(())
}
