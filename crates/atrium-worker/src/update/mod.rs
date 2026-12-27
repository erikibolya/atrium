//! Worker self-update verification, drain/staging and reviewed-commit checkout sync (P3-09).
//!
//! Modules:
//! - [`policy`] — trusted key configuration, signature verifier wiring (fixture-only verifier for
//!   tests; production fails closed until a real release verifier is injected), honest build
//!   profile reporting and stale-renderer `design.render` gate.
//! - [`drain`] — explicit-clock drain state machine and runtime `DrainGate` interface.
//! - [`sync`] — reviewed-commit checkout sync to `origin/dev` using the P2-03 worktree layout/locks
//!   and P2-04 bounded isolated git runner (fast-forward/non-force only; never `main`/`master`;
//!   credentials never embedded in URLs/logs/errors; dirty worktrees untouched).
//! - [`install`] — signed manifest verification, confined staging, component hash verification,
//!   atomic release pointer swap and restart handoff (`exit-for-restart` for systemd
//!   `Restart=always`); failures before swap leave the old release intact.
//! - [`gate`] — command handler wrappers (`StaleBuildGuard`, `UpdateAwareExecutor`) for wiring
//!   into the P2-02 worker runtime without editing P2-06 executor files.
//!
//! # Production fail-closed notes
//!
//! * No release signing keys are committed. The deterministic fixture verifier is for tests and
//!   fixtures only; production verification fails closed when no trusted key or real verifier is
//!   configured.
//! * The default artifact fetcher and drain gate fail closed until the release bundle transport
//!   and runtime lease observer are wired by the orchestrator/owner deployment.
//! * Worker configuration is read only through explicit lookup functions; pure policy rules live
//!   in `atrium_contracts::updates` and never depend on the host environment.

pub mod bridge;
pub mod delete_cleanup_bridge;
pub mod drain;
pub mod gate;
pub mod install;
pub mod policy;
pub mod sync;
pub mod sync_bridge;

pub use bridge::{LatestUpdateDispatch, UpdateJobOutcome, WorkerUpdateBridge};
pub use delete_cleanup_bridge::{DeleteCleanupJobOutcome, WorkerDeleteCleanupBridge};
pub use drain::{
    DrainController, DrainFinish, DrainGate, DrainGateError, DrainMode, DrainObservation,
    DrainReport, ImmediateDrainGate, UnwiredDrainGate,
};
pub use gate::{
    NoPendingUpdateDispatch, PendingUpdateDispatchProvider, StaleBuildGuard, UpdateAwareExecutor,
    first_party_renderer_profile,
};
pub use install::{
    CurrentReleasePointer, ExitForRestartRequester, RestartOutcome, RestartPlan, RestartRequester,
    UnavailableArtifactFetcher, UpdateArtifactFetcher, UpdateExecutionReport, UpdateExecutor,
    UpdateFailure, read_current_pointer,
};
pub use policy::{
    DEFAULT_MAX_ARTIFACT_BYTES, FailClosedUpdateVerifier, FixtureUpdateVerifier,
    GIT_ALLOW_LOCAL_REMOTE_ENV, GIT_CREDENTIAL_HELPER_ENV, MAX_ALLOWED_ARTIFACT_BYTES, RestartMode,
    UPDATE_MAX_ARTIFACT_BYTES_ENV, UPDATE_RESTART_MODE_ENV, UPDATE_ROOT_ENV,
    UPDATE_TRUSTED_KEYS_ENV, UPDATE_TRUSTED_KEYS_FILE_ENV, UpdateConfigError, UpdateVerifierConfig,
    WorkerBuildProfile, WorkerUpdateConfig, manifest_matches_expectation, parse_trusted_keys,
    renderer_stale_command_error,
};
pub use sync::{
    CheckoutSyncOutcome, CheckoutSyncPolicy, CheckoutSyncRequest, CheckoutSyncService,
    ProtectedIntegrationSyncOutcome, ProtectedIntegrationSyncRequest,
    ProtectedIntegrationVerifyOutcome, ProtectedIntegrationVerifyRequest, SyncError,
};
pub use sync_bridge::{CheckoutSyncJobOutcome, WorkerCheckoutSyncBridge};
