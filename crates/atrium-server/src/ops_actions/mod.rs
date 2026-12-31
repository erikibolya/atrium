//! Admin-only Atrium Ops operations actions (P7-03).
//!
//! Every action is typed with a required `reason_code` plus a bounded optional note, is audited
//! (`audit_events`, redacted, with actor/target/outcome/`request_id`/reason) and emits a realtime
//! `ops.action_performed` event in the same transaction, supports `Idempotency-Key` replay using
//! the shared `knowledge_idempotency_keys` table, and reuses domain services/rules:
//!
//! - project loops call the P3-01 persisted loop state machine (`set_project_loop_state_in_tx`)
//!   and wake the supervisor after commit;
//! - stuck-run recovery calls the P2-01 expiry/task-budget rules and retry requeues failed runs
//!   through the real task/enqueue helpers (never fabricating runs/attempts);
//! - worker revoke sets `revoked_at`/`status = offline` and revokes bound agent tokens in one
//!   transaction (immediate claim rejection/401);
//! - PAT/agent-token/session revoke uses the P1-02/P1-05 repositories so revocation is immediate
//!   on the next request;
//! - backup verify reuses P4-01 `verify_backup`/`backup_metadata_digest` (counts/hashes only);
//!   restore drills are planned here and executed by the CLI against disposable DB/artifact dirs.
//!
//! Routes (all under `/api/v1/ops`):
//!
//! - `GET /loops` — bounded project loops read model (`ops:read`/`ops:admin` PAT or session);
//! - `POST /actions/loops/{project_id}/pause|resume|drain`;
//! - `POST /actions/runs/{run_id}/recover|retry`;
//! - `POST /actions/workers/{worker_id}/revoke`;
//! - `POST /actions/workers/{worker_id}/capacity`;
//! - `POST /actions/workers/{worker_id}/project-allowlist` (interactive owner/admin session only);
//! - `POST /actions/pat-tokens/{token_id}/revoke`;
//! - `POST /actions/agent-tokens/{token_id}/revoke`;
//! - `POST /actions/sessions/{session_id}/revoke`;
//! - `POST /actions/accounts/{account_id}/sessions/revoke`;
//! - `POST /actions/backup/verify` and `POST /actions/backup/restore-drill-plan`.
//!
//! Auth matrix: owner/admin sessions (cookie + CSRF on unsafe methods) or owner/admin-owned PATs
//! with `ops:action` or `ops:admin` for mutations (`ops:read`/`ops:admin` for reads); read-only
//! PATs are denied mutations; agent tokens and non-admin accounts are denied with the standard
//! error envelope. Audit action keys are additive custom keys: `ops.loop_paused`,
//! `ops.loop_resumed`, `ops.loop_drained`, `ops.run_recovered`, `ops.run_retried`,
//! `ops.worker_revoked`, `ops.worker_capacity_updated`, `ops.worker_project_allowed`,
//! `ops.pat_revoked`,
//! `ops.agent_token_revoked`, `ops.session_revoked`, `ops.account_sessions_revoked`,
//! `ops.backup_verified`, `ops.restore_drill_planned` and `ops.action_denied`.

mod backup;
mod drain;
mod http;
mod loop_actions;
mod revocations;
mod run_actions;
mod worker_capacity;
mod worker_project_allowlist;

use axum::Router;

use crate::AppState;

pub use backup::{
    load_backup_database_summary, restore_drill_plan, run_backup_verification, verification_view,
};

/// Returns the Ops actions router merged by [`crate::build_router`].
pub fn router() -> Router<AppState> {
    Router::new()
        .merge(loop_actions::router())
        .merge(run_actions::router())
        .merge(revocations::router())
        .merge(worker_capacity::router())
        .merge(worker_project_allowlist::router())
        .merge(backup::router())
        .merge(drain::router())
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}
