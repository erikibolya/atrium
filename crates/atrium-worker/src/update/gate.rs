//! Worker command-handler integration: stale renderer gate for `design.render` and signed
//! `worker.update` dispatch execution (P3-09).
//!
//! The worker runtime composes handler wrappers without changing P2-06 executor files: wrap the
//! real executor with [`StaleBuildGuard`] so a stale/mismatched build never executes
//! `design.render`, and/or wrap with [`UpdateAwareExecutor`] to handle `worker.update` commands
//! from a pending signed dispatch source while delegating other commands.

use std::sync::Arc;

use atrium_contracts::renderer::RendererRegistration;
use atrium_contracts::time::Timestamp;
use atrium_contracts::updates::{PlatformExpectation, WorkerUpdateJobDispatch};
use atrium_contracts::worker::{
    CommandError, CommandPayload, CommandResultPayload, WorkerUpdateCommandPayload,
    WorkerUpdateResult,
};

use crate::runtime::{CommandContext, CommandExecutionResult, CommandHandler, HandlerFuture};

use super::install::{UpdateExecutionReport, UpdateExecutor, UpdateFailure};
use super::policy::WorkerBuildProfile;

/// Source of a pending signed update dispatch matching a `worker.update` command payload.
pub trait PendingUpdateDispatchProvider: Send + Sync {
    /// Returns the signed manifest/job dispatch for the payload, if one is pending.
    fn dispatch_for(&self, payload: &WorkerUpdateCommandPayload)
    -> Option<WorkerUpdateJobDispatch>;
}

/// Fail-closed dispatch provider used until the worker polling integration supplies dispatches.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoPendingUpdateDispatch;

impl PendingUpdateDispatchProvider for NoPendingUpdateDispatch {
    fn dispatch_for(
        &self,
        _payload: &WorkerUpdateCommandPayload,
    ) -> Option<WorkerUpdateJobDispatch> {
        None
    }
}

/// Command handler wrapper blocking `design.render` when the worker build/renderers are stale.
pub struct StaleBuildGuard {
    inner: Arc<dyn CommandHandler>,
    profile: WorkerBuildProfile,
    expected: PlatformExpectation,
}

impl StaleBuildGuard {
    /// Wraps `inner` with stale-build/renderer gating.
    #[must_use]
    pub fn new(
        inner: Arc<dyn CommandHandler>,
        profile: WorkerBuildProfile,
        expected: PlatformExpectation,
    ) -> Self {
        Self {
            inner,
            profile,
            expected,
        }
    }
}

impl CommandHandler for StaleBuildGuard {
    fn handle(&self, context: CommandContext) -> HandlerFuture<'_> {
        Box::pin(async move {
            if let Some(error) = self
                .profile
                .design_render_gate_error(&self.expected, &context.command)
            {
                context
                    .events
                    .emit_log(
                        "warn",
                        "Design command blocked: stale worker build or renderer",
                    )
                    .await;
                return CommandExecutionResult::failed(error);
            }
            self.inner.handle(context).await
        })
    }
}

/// Command handler wrapper routing `worker.update` commands through the signed update executor.
pub struct UpdateAwareExecutor {
    inner: Arc<dyn CommandHandler>,
    profile: WorkerBuildProfile,
    expected: PlatformExpectation,
    executor: Arc<UpdateExecutor>,
    dispatch_provider: Arc<dyn PendingUpdateDispatchProvider>,
    clock: Arc<dyn Fn() -> Timestamp + Send + Sync>,
}

impl UpdateAwareExecutor {
    /// Creates a composite command handler.
    #[must_use]
    pub fn new(
        inner: Arc<dyn CommandHandler>,
        profile: WorkerBuildProfile,
        expected: PlatformExpectation,
        executor: Arc<UpdateExecutor>,
        dispatch_provider: Arc<dyn PendingUpdateDispatchProvider>,
        clock: Arc<dyn Fn() -> Timestamp + Send + Sync>,
    ) -> Self {
        Self {
            inner,
            profile,
            expected,
            executor,
            dispatch_provider,
            clock,
        }
    }

    fn update_failure_result(report: &UpdateExecutionReport) -> CommandExecutionResult {
        let failure = report.failure.clone().unwrap_or_else(|| {
            UpdateFailure::new("installed", "update_failed", "Update failed.", false)
        });
        CommandExecutionResult::failed(CommandError::new(
            failure.code,
            atrium_contracts::domain::ProtocolFailureClass::Infrastructure,
            failure.retryable,
            failure.message,
        ))
    }
}

impl CommandHandler for UpdateAwareExecutor {
    fn handle(&self, context: CommandContext) -> HandlerFuture<'_> {
        Box::pin(async move {
            if let CommandPayload::WorkerUpdate(payload) = &context.command.payload {
                if let Some(rejection) = self.executor.standalone_rejection() {
                    return Self::update_failure_result(&rejection);
                }
                let Some(dispatch) =
                    self.dispatch_provider
                        .dispatch_for(payload)
                        .filter(|dispatch| {
                            dispatch.payload == *payload && !dispatch.status.is_terminal()
                        })
                else {
                    return CommandExecutionResult::failed(CommandError::new(
                        "missing_signed_manifest",
                        atrium_contracts::domain::ProtocolFailureClass::Infrastructure,
                        false,
                        "No signed update manifest is available for this worker.update command.",
                    ));
                };
                let now = (self.clock)();
                let report = self.executor.execute(&dispatch, now);
                context
                    .events
                    .emit_phase(if report.succeeded() {
                        "update_restart_handoff"
                    } else {
                        "update_failed"
                    })
                    .await;
                if report.succeeded() {
                    CommandExecutionResult::succeeded(CommandResultPayload::WorkerUpdate(
                        WorkerUpdateResult {
                            installed_version: report.installed_version.clone().unwrap_or_default(),
                            restart_scheduled: report.restart_scheduled,
                            drained: report.drained,
                        },
                    ))
                } else {
                    Self::update_failure_result(&report)
                }
            } else {
                if let Some(error) = self
                    .profile
                    .design_render_gate_error(&self.expected, &context.command)
                {
                    context
                        .events
                        .emit_log(
                            "warn",
                            "Design command blocked: stale worker build or renderer",
                        )
                        .await;
                    return CommandExecutionResult::failed(error);
                }
                self.inner.handle(context).await
            }
        })
    }
}

/// Returns renderer registrations matching the worker's installed first-party adapters.
#[must_use]
pub fn first_party_renderer_profile(
    adapter_version: &str,
    protocol_versions: &[u32],
) -> Vec<RendererRegistration> {
    atrium_contracts::updates::FIRST_PARTY_RENDERERS
        .iter()
        .map(|name| RendererRegistration {
            name: *name,
            adapter_version: adapter_version.to_owned(),
            protocol_versions: protocol_versions.to_vec(),
        })
        .collect()
}
