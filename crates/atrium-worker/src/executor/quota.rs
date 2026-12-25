//! Best-effort subscription telemetry. Independent of event batching, retries and command outcome.
use super::session::SessionRequest;
use crate::{
    client::WorkerClient,
    opencode::{OpenCodeRuntime, quota::collect},
    protocol::timestamp_now,
    runtime::CommandContext,
};
use atrium_contracts::{
    quota::{Boundary, Edge, Report, Status},
    worker::CommandPayload,
};
use std::time::Duration;

/// PostgreSQL stores one immutable pair per run. A format correction belongs
/// to the original review, even when it needs a fresh `OpenCode` process.
#[derive(Default)]
pub(super) struct ReviewMeter {
    started: bool,
    last: Option<Boundary>,
}

impl ReviewMeter {
    pub(super) async fn finish(self, context: &CommandContext) {
        if self.started {
            let end = self.last.unwrap_or_else(|| Boundary {
                at_ms: timestamp_now().unix_millis(),
                status: Status::Interrupted,
                readings: Vec::new(),
            });
            send(context, Edge::After, end).await;
        }
    }
}

pub(super) async fn capture(
    context: &CommandContext,
    request: &SessionRequest,
    runtime: &dyn OpenCodeRuntime,
    version: &str,
    edge: Edge,
    interrupted: bool,
    mut review: Option<&mut ReviewMeter>,
) {
    let CommandPayload::RunTask(payload) = &context.command.payload else {
        return;
    };
    // The server binds a single pair to the dispatched planner on orchestration runs.
    // A separate plan review may use another subscription. Both sessions still report
    // token and cost usage through the regular phase ledger.
    let measured = if super::orchestrator::is_orchestrator(payload) {
        "agent"
    } else {
        "reviewer"
    };
    if request.source != measured {
        return;
    }
    if edge == Edge::Before
        && let Some(meter) = review.as_deref_mut()
    {
        // A dropped prompt must not retain the preceding session's successful end.
        meter.last = None;
        if std::mem::replace(&mut meter.started, true) {
            return;
        }
    }
    let ended = timestamp_now().unix_millis();
    let (status, readings) = if interrupted {
        (Status::Interrupted, vec![])
    } else {
        collect(
            runtime,
            &request.working_directory,
            version,
            request.model.as_deref(),
        )
        .await
    };
    let at_ms = if edge == Edge::Before {
        timestamp_now().unix_millis()
    } else {
        ended
    };
    let boundary = Boundary {
        at_ms,
        status,
        readings,
    };
    if edge == Edge::After
        && let Some(meter) = review
    {
        meter.last = Some(boundary);
    } else {
        send(context, edge, boundary).await;
    }
}

async fn send(context: &CommandContext, edge: Edge, boundary: Boundary) {
    let command = &context.command;
    let Some(run_id) = command.run_id else { return };
    let Ok(client) = WorkerClient::new(context.services.config()) else {
        return;
    };
    let report = Report {
        lease_id: command.lease_id.as_uuid(),
        lease_token: command.lease_token.clone(),
        run_id: run_id.as_uuid(),
        edge,
        boundary,
    };
    // Never bubble telemetry failures into the lease or review paths, even for 401/409.
    let _ = tokio::time::timeout(
        Duration::from_millis(500),
        client.report_quota(command.command_id, &report),
    )
    .await;
}
