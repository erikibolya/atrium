//! Background supervisor loop runner wiring for `main.rs`.

use tokio::task::JoinHandle;

use crate::AppState;
use crate::audit::redact_log_message;
use crate::queue::QueueService;
use crate::supervisor::broker::{
    WakeReason, supervisor_wake_generation, wait_for_supervisor_wake, wake_supervisor,
};
use crate::supervisor::config::SupervisorConfig;
use crate::supervisor::model::SupervisorQueueState;
use crate::supervisor::service::SupervisorService;

/// Spawns the deterministic supervisor loop when enabled by configuration.
///
/// The loop runs an idempotent lease recovery sweep and a deterministic tick with the server
/// clock, waits on the coalesced wake broker or the durable periodic fallback interval, and never
/// relies on an in-memory wake alone. A wake arriving while a tick is in progress is observed by
/// comparing broker generations and triggers an immediate follow-up tick.
#[must_use]
pub fn spawn_supervisor_loop(state: AppState) -> Option<JoinHandle<()>> {
    let config = SupervisorConfig::from_server_config(state.config());
    if !config.enabled {
        return None;
    }
    Some(tokio::spawn(async move {
        let service = SupervisorService::with_config(state.pool().clone(), config.clone())
            .with_clock(state.auth().clock().clone())
            .with_artifact_store(state.artifact_store());
        let queue = QueueService::for_server(&state);
        loop {
            let observed = supervisor_wake_generation();
            let now = state.auth().now();
            match queue.recover_expired(now).await {
                Ok(report)
                    if !report.recovered_commands.is_empty()
                        || !report.workers_marked_offline.is_empty() =>
                {
                    wake_supervisor(WakeReason::RecoverySweep);
                    tracing::info!(
                        recovered_commands = report.recovered_commands.len(),
                        workers_marked_offline = report.workers_marked_offline.len(),
                        "supervisor recovery sweep completed"
                    );
                }
                Ok(_) => {}
                Err(error) => {
                    tracing::warn!(
                        error = %redact_log_message(&error.to_string()),
                        "supervisor recovery sweep failed"
                    );
                }
            }
            let queue_state = match service.tick(now).await {
                Ok(outcome) => {
                    if outcome.published {
                        tracing::debug!(
                            sequence = outcome.plan.as_ref().map_or(0, |plan| plan.sequence),
                            enqueued = outcome.enqueued_command_ids.len(),
                            cancelled = outcome.cancelled_commands,
                            queue_state = outcome.queue_state.as_str(),
                            "supervisor plan published"
                        );
                    }
                    outcome.queue_state
                }
                Err(error) => {
                    tracing::warn!(
                        error = %redact_log_message(&error.to_string()),
                        "supervisor tick failed"
                    );
                    SupervisorQueueState::Running
                }
            };
            if supervisor_wake_generation() != observed {
                continue;
            }
            let timeout = match queue_state {
                SupervisorQueueState::Stopped => config.wake_fallback,
                SupervisorQueueState::Running => config.tick_interval,
            };
            wait_for_supervisor_wake(observed, timeout).await;
        }
    }))
}
