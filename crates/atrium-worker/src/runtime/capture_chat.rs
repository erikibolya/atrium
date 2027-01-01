//! Explicitly enabled worker lane. No worktree, checkout, tools or task executor.
use super::{ActiveCommand, SharedState, timestamp_now};
use crate::{
    client::WorkerClient,
    exec::CancelToken,
    opencode::{EventMode, OpenCodeClient, RuntimeScope},
    runtime::{Cancellation, WorkerServices},
};
use atrium_contracts::{
    capture_chat::{Completion, Job},
    ids::{CommandId, LeaseId, WorkerId},
    time::Timestamp,
};
use std::time::Duration;
use tokio::time::Instant;

// Include transport, process startup and all session operations in one window.
// Allow time to abort, collect final usage and return the authenticated result.
const RESULT_MARGIN: Duration = Duration::from_secs(15);

fn inference_deadline(requested: Instant, lease_ttl_ms: u64) -> Option<Instant> {
    let budget = Duration::from_millis(lease_ttl_ms).checked_sub(RESULT_MARGIN)?;
    requested.checked_add(budget)
}

struct Turn<'a> {
    state: &'a SharedState,
    id: CommandId,
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.state.remove(self.id);
    }
}

// Include private turns in slot accounting, shutdown and cancellation heartbeats.
// The taskless lease has no renewal loop and never carries the image in the heartbeat.
fn register<'a>(state: &'a SharedState, job: &Job, cancel: &Cancellation) -> Option<Turn<'a>> {
    let id = CommandId::from_uuid(job.command_id);
    let started_at = timestamp_now();
    let expiry = started_at
        .unix_millis()
        .checked_add(i64::try_from(job.lease_ttl_ms).ok()?)?;
    let lease = ActiveCommand {
        lease_id: LeaseId::from_uuid(job.lease_id),
        lease_deadline: super::local_lease_deadline(
            Timestamp::from_unix_millis(expiry).ok()?,
            job.lease_ttl_ms,
        ),
        started_at,
        progress: 0.0,
        cancellation: cancel.clone(),
    };
    let mut active = state.active.lock().ok()?;
    if let std::collections::hash_map::Entry::Vacant(slot) = active.entry(id) {
        slot.insert(lease);
        Some(Turn { state, id })
    } else {
        None
    }
}

pub(super) async fn process(
    client: &WorkerClient,
    worker_id: WorkerId,
    services: &WorkerServices,
    model: &str,
    shutdown: &Cancellation,
    state: &SharedState,
) {
    let requested = Instant::now();
    let Ok(Some(job)) = client.claim_chat(worker_id).await else {
        return;
    };
    let cancel = Cancellation::new();
    let Some(_turn) = register(state, &job, &cancel) else {
        return;
    };
    let mut result = Completion {
        worker_id,
        command_id: job.command_id,
        lease_id: job.lease_id,
        lease_token: job.lease_token.clone(),
        reply: None,
        usage: None,
        unsupported_image: false,
    };
    if let Some(deadline) = inference_deadline(requested, job.lease_ttl_ms)
        && deadline > Instant::now()
        && !shutdown.is_cancelled()
        && state.claiming_allowed()
    {
        execute(&job, services, model, &cancel, deadline, &mut result).await;
    }
    if let Err(e) = client.finish_chat(&result).await
        && e.is_retryable()
    {
        let _ = client.finish_chat(&result).await;
    }
}

async fn execute(
    job: &Job,
    services: &WorkerServices,
    model: &str,
    shutdown: &Cancellation,
    deadline: Instant,
    result: &mut Completion,
) {
    let mut config = crate::executor::isolated_config(
        services,
        deadline.saturating_duration_since(Instant::now()),
        Some(100_000),
    );
    config.request_timeout = config.request_timeout.min(Duration::from_secs(5));
    // The scratch directory can sit under a project root. Ancestor projects
    // must not supply instructions, plugins or settings to a private session.
    config = config.with_process_secret_env("OPENCODE_DISABLE_PROJECT_CONFIG", "true");
    if config.basic_auth_password.is_none() || config.process.is_none() {
        return;
    }
    config.event_mode = EventMode::Poll;
    let Ok(runtime) = OpenCodeClient::with_runner(config, services.runner().clone()) else {
        return;
    };
    let root = services
        .config()
        .tmp_root()
        .join(format!("capture-{}", job.command_id));
    if std::fs::create_dir(&root).is_err() {
        return;
    }
    let directory = root.join("empty");
    let start = async {
        std::fs::create_dir(&directory).ok()?;
        runtime
            .start_runtime(RuntimeScope {
                working_directory: Some(directory.clone()),
                run_root: Some(root.clone()),
            })
            .await
            .ok()?;
        Some(())
    };
    let startup_deadline = deadline.min(Instant::now() + Duration::from_secs(30));
    let started = tokio::select! {
        () = shutdown.cancelled() => false,
        outcome = tokio::time::timeout_at(startup_deadline,start) => matches!(outcome,Ok(Some(()))),
    };
    if started && deadline > Instant::now() && !shutdown.is_cancelled() {
        let cancel = CancelToken::new();
        let discussion = runtime.discuss(job, &directory, model, cancel.clone());
        tokio::pin!(discussion);
        let outcome = tokio::select! {
            biased;
            () = shutdown.cancelled() => None,
            () = tokio::time::sleep_until(deadline) => None,
            response = &mut discussion => Some(response),
        };
        // A per-turn timeout must not cancel the worker. Let the turn settle
        // partial usage, but never accept a reply produced during cancellation.
        if let Some(response) = outcome {
            match response {
                Ok((reply, usage, unsupported)) => {
                    result.reply = reply;
                    result.usage = usage;
                    result.unsupported_image = unsupported;
                }
                Err(error) => tracing::warn!(code = error.code(), "capture session failed"),
            }
        } else {
            cancel.cancel();
            if let Ok((_, usage, _)) = discussion.await {
                result.usage = usage;
            }
        }
    }
    let _ = runtime.stop_runtime().await;
    if std::fs::remove_dir_all(&root).is_err() {
        tracing::warn!("capture runtime cleanup failed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_deadline_includes_claim_transport_and_never_extends_a_short_lease() {
        let sent = Instant::now();
        assert_eq!(
            inference_deadline(sent, 120_000),
            Some(sent + Duration::from_secs(105))
        );
        assert_eq!(
            inference_deadline(sent, 20_000),
            Some(sent + Duration::from_secs(5))
        );
        assert_eq!(inference_deadline(sent, 15_000), Some(sent));
        assert_eq!(inference_deadline(sent, 14_999), None);
    }
}
