//! Deterministic single-supervisor loop, fair-share plan publication and drain state (P3-01).
//!
//! # Overview
//!
//! The supervisor owns scheduling, plan publication, wake coalescing and drain state. It never
//! duplicates queue/lease/task storage: tasks, commands, leases, events and project loop state stay
//! in the P2-01 tables and are mutated through the shared queue helpers and state machines.
//!
//! - [`planner`] is the pure deterministic scheduler over [`atrium_core::fair_share`] and
//!   [`atrium_core::boost`] rules. It never reads a clock, database or environment.
//! - [`service::SupervisorService`] loads a transactional snapshot from PostgreSQL, calls the
//!   budget gate (`budgets::gate_and_reserve_in_tx`), publishes immutable plan snapshots and
//!   enqueues/reconciles `run_task` commands in the same transaction under a durable single-writer
//!   lock.
//! - [`broker`] coalesces in-process wake triggers; the runner also performs a durable periodic
//!   Postgres tick fallback so a lost wake or restart never strands work.
//! - [`runner`] wires the background loop into `main.rs`; `api::loops` uses the project loop
//!   transition service to drive supervisor state and emit one-shot drain completion events.
//!
//! # Event/audit names (open strings, additive for the contracts event catalog)
//!
//! - `supervisor.plan_published` — immutable plan snapshot published (global stream).
//! - `supervisor.queue_started` / `supervisor.queue_stopped` — queue-empty stop/restart.
//! - `supervisor.command_cancelled` — queued command cancelled for a budget wait.
//! - `supervisor.project_drained` — project loop reached zero active leases while draining.
//! - `supervisor.deploy_drain_started` / `supervisor.deploy_drain_drained` /
//!   `supervisor.deploy_drain_timed_out` / `supervisor.deploy_drain_resumed` — deploy drain
//!   lifecycle (global stream).
//!
//! All payloads are redacted and bounded before persistence by the shared event/audit helpers.

pub mod broker;
pub mod config;
pub mod error;
pub mod gates;
pub mod http;
pub mod model;
pub mod planner;
pub mod ready_wait;
pub mod runner;
pub mod service;

pub use broker::{
    WakeBroker, WakeReason, supervisor_wake_generation, wait_for_supervisor_wake, wake_supervisor,
};
pub use config::SupervisorConfig;
pub use error::SupervisorError;
pub use http::router;
pub use model::{
    DeployDrainStatus, PlanDecision, PlanEntry, PlanSnapshot, PlanSummary, SupervisorQueueState,
    SupervisorStateSnapshot, TickOutcome,
};
pub use planner::{PlannerInput, PlannerOutput, PlannerProject, PlannerTask, compute_plan};
pub use runner::spawn_supervisor_loop;
pub use service::{
    SupervisorService, apply_project_loop_transition_in_tx, cancel_queued_commands_for_tasks_in_tx,
    deploy_drain_active, deploy_draining_in_tx, evaluate_project_drains_in_tx,
    set_project_loop_state, set_project_loop_state_in_tx,
};

/// Convenience alias for the supervisor wake helper used by small handler hooks.
pub fn wake(reason: WakeReason) {
    wake_supervisor(reason);
}
