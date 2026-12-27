//! Durable queue, leases, worker commands, task/run runtime schema and event repository (P2-01).
//!
//! P2-01 owns migration `0002_runtime.sql` and this module; server wiring lives in `lib.rs`.
//!
//! # Integration surfaces
//!
//! - **P2-02 worker protocol routes** use [`QueueService::claim_next`],
//!   [`QueueService::renew_lease`], [`QueueService::release_lease`],
//!   [`QueueService::append_worker_events`], [`QueueService::complete_command`] (with a
//!   completion hook), [`QueueService::heartbeat_worker`] and [`QueueService::fetch_events`].
//!   `ClaimedCommand.lease_token` is returned once in plaintext; only its SHA-256 hash is stored
//!   in `worker_commands.lease_token_hash`. Lease/result/event operations validate owner worker,
//!   lease id, token hash and server-time expiry and return [`QueueError::LeaseLost`] (409
//!   `lease_lost`) on any mismatch, stale lease or terminal lost command.
//! - **P2-06 run/review services** implement [`CommandCompletionHook`], receiving a
//!   [`CompletionContext`] and the same `sqlx::Transaction` as the result update, and use the
//!   exported transaction helpers in [`tx`] (`transition_task_in_tx`, `transition_run_in_tx`,
//!   `update_run_in_tx`, `enqueue_run_task_in_tx`, `enqueue_merge_run_in_tx`,
//!   `insert_review_decision_in_tx`, `append_event_in_tx`) to commit state/events atomically.
//! - **P2-07 HTTP/SSE** uses [`QueueService::queue_task`], [`QueueService::cancel_task`],
//!   [`QueueService::create_task`], [`QueueService::list_tasks`], [`QueueService::update_task`],
//!   [`QueueService::fetch_events`] / [`QueueService::latest_event_seq`] for replay by
//!   `Last-Event-ID`/`after_seq`, and [`QueueService::get_project_loop`] /
//!   [`QueueService::set_project_loop_state`] for minimal loop state. Map [`QueueError`] into the
//!   shared error envelope with `let api_error: crate::error::ApiError = error.into();`.
//!
//! # Guarantees
//!
//! - Claims use `SELECT ... FOR UPDATE OF c SKIP LOCKED`, are filtered by agent-token project
//!   allowlist, project active status, active project loop and supported kinds, ordered by
//!   `priority DESC, created_at ASC, id ASC`, and serialized per worker row to enforce capacity.
//! - Task/run transitions reuse `atrium-core` state machines; infrastructure lease loss uses
//!   `AttemptBudget::apply_failure` (refunds the claimed agent attempt, spends the infrastructure
//!   budget) and persists the resulting statuses with `WHERE status = expected AND revision =
//!   expected` guards.
//! - Events live in the append-only `events` table (DB trigger rejects UPDATE/DELETE/TRUNCATE),
//!   written in the same transaction as domain mutations. Payloads/results are recursively
//!   redacted with `atrium-core::redaction` and capped at [`MAX_PAYLOAD_BYTES`] /
//!   [`MAX_RESULT_BYTES`] before insert.
//! - All functions accept explicit `now: OffsetDateTime` timestamps so lease expiry/recovery tests
//!   are deterministic and never sleep. Production callers pass the server clock; worker-supplied
//!   timestamps never decide expiry.

pub mod agents;
pub(crate) mod claim;
pub(crate) mod contention;
pub(crate) mod delivery;
pub mod dependencies;
pub mod error;
pub(crate) mod evidence;
pub mod model;
pub mod rows;
pub mod service;
pub mod tx;

pub use dependencies::{
    MAX_TASK_DEPENDENCIES, hydrate_task_dependencies, load_task_dependency_ids,
    load_task_dependency_map, remove_task_dependency_edges_in_tx, sync_task_dependencies_in_tx,
    task_dependencies_satisfied, validate_task_dependency_ids,
};
pub use error::QueueError;
pub use model::{
    AppendWorkerEventsRequest, CancelCommandRequest, CancelTaskRequest, ClaimContext,
    ClaimedCommand, CommandCancelOutcome, CommandCompletionHook, CommandCompletionStatus,
    CommandKind, CommandStatus, CompleteCommandRequest, CompletionContext, CompletionHookFuture,
    CompletionOutcome, CreateTaskInput, DEFAULT_EVENT_FETCH_LIMIT, EnqueueMergeRunRequest,
    EnqueueOutcome, EnqueueRunTaskRequest, EventBatchAck, EventQuery, EventRecord,
    InsertReviewDecisionInput, LeaseRenewal, MAX_EVENT_BATCH_SIZE, MAX_EVENT_FETCH_LIMIT,
    MAX_PAYLOAD_BYTES, MAX_REASON_CHARS, MAX_RESULT_BYTES, MAX_TASK_TEXT_CHARS,
    MAX_TASK_TITLE_CHARS, MAX_VERIFY_OUTPUT_CHARS, NoopCompletionHook, ProjectLoopRecord,
    ProjectLoopState, ProjectLoopStopReason, ProjectLoopTransitionOptions, QueueActor,
    QueueTaskOutcome, QueueTaskRequest, RecoveredCommand, RecoveryReport, ReleaseLeaseRequest,
    RenewLeaseRequest, ReviewDecisionRecord, ReviewDecisionSource, ReviewDecisionVerdict,
    RunRecord, RunRecoveryOutcome, RunTransitionInput, SetProjectLoopStateRequest,
    TaskCancelOutcome, TaskListFilter, TaskRecord, TaskReviewStateInput, TaskTransitionInput,
    UpdateRunInput, UpdateTaskInput, WorkerCommandRecord, WorkerEventInput, WorkerHeartbeatUpdate,
    WorkerRecord, WorkerRevocationOutcome, WorkerStatus, parse_failure_class, parse_failure_reason,
    parse_run_status, parse_task_kind, parse_task_status,
};
pub use service::{
    DEFAULT_LEASE_TTL, DEFAULT_WORKER_OFFLINE_AFTER, MAX_LEASE_EXTEND, QueueConfig, QueueService,
    effective_capacity_limit, recover_run_in_tx, revoke_worker_in_tx,
};
pub use tx::{
    NewEvent, append_event_in_tx, apply_project_loop_transition_in_tx, cancel_command_in_tx,
    cancel_task_in_tx, create_task_in_tx, create_task_with_dependencies_in_tx,
    enqueue_merge_run_in_tx, enqueue_run_task_in_tx, insert_review_decision_in_tx, load_run_in_tx,
    load_task_in_tx, lock_run_in_tx, lock_task_in_tx, record_audit_in_tx,
    set_project_loop_state_in_tx, transition_run_in_tx, transition_task_in_tx, update_run_in_tx,
    update_task_in_tx, update_task_review_state_in_tx, update_task_with_dependencies_in_tx,
};
