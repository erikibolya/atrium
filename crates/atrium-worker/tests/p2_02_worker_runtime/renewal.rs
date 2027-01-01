//! A live worker heartbeat does not renew individual commands.
use super::*;
use atrium_worker::runtime::PhaseAuthorizationError;
use std::time::Instant;

const LONG_LEASE_MS: i64 = 5_400_000;

async fn outage(envelope_ms: i64, accepted: usize, fault: Option<FakeReply>) {
    let server = FakeWorkerServer::start().await;
    let fixture = RuntimeFixture::new("renewal-outage");
    let command = id_command(0xe1);
    let lease = id_lease(0xe1);
    if let Some(reply) = fault {
        *server.state.periodic_fault.lock().unwrap() = Some((accepted, reply));
    } else {
        // A successful HTTP response arriving after expiry cannot revive the command.
        server
            .state
            .periodic_delay_ms
            .store(5_000, Ordering::SeqCst);
    }
    let handler = Arc::new(ScriptedHandler::new(success_result()).wait_for_cancel_on(command));
    let captured = Arc::clone(&handler.captured);
    let runtime = WorkerRuntime::new(fixture.config(server.base_url()), handler).unwrap();
    let shutdown = Cancellation::new();
    let issued = Instant::now();
    server.push_command(sample_envelope(command, lease, envelope_ms));
    let worker = tokio::spawn(runtime.run_with_shutdown(shutdown.clone()));
    let delivered = server
        .wait_for(Duration::from_secs(3), |state| {
            worker.is_finished() || !state.results.lock().unwrap().is_empty()
        })
        .await;
    // Shutdown itself can trigger a cancelled delivery. Inspect the result first.
    let reason = captured
        .lock()
        .unwrap()
        .first()
        .and_then(Cancellation::reason);
    let attempts = server.result_attempts();
    let requests = server.requests();
    let stopped = worker.is_finished();
    shutdown.cancel(CommandCancelReason::Shutdown);
    tokio::time::timeout(Duration::from_secs(5), worker)
        .await
        .expect("shutdown")
        .unwrap()
        .unwrap();
    assert!(!stopped);
    let path = format!("/api/v1/worker/leases/{lease}/heartbeat");
    let renewals: Vec<_> = requests.iter().filter(|r| r.path == path).collect();
    assert!(
        renewals.len() > accepted,
        "periodic fault was never reached"
    );
    for request in &renewals {
        let body: LeaseExtendRequest = serde_json::from_str(&request.body).unwrap();
        assert_eq!(body.extend_ms, envelope_ms.min(1_000).unsigned_abs());
    }
    assert_eq!(reason, Some(CommandCancelReason::LeaseLost));
    assert!(delivered);
    assert_eq!(attempts.len(), 1);
    let (id, result) = &attempts[0];
    assert_eq!(*id, command);
    assert_eq!(result.status, CommandResultStatus::Cancelled);
    assert_eq!(result.error.as_ref().unwrap().code, "lease_lost");
    assert_eq!(result.usage.unwrap().cost_micros, 5);
    let anchor = if accepted == 0 {
        issued
    } else {
        renewals[accepted - 1].received_at
    };
    let end = requests
        .iter()
        .find(|r| r.path.ends_with("/result"))
        .unwrap();
    assert!(
        end.received_at.duration_since(anchor)
            >= Duration::from_millis(envelope_ms.min(1_000).unsigned_abs() - 10),
        "lost the lease before its last acknowledged TTL"
    );
    if envelope_ms < 1_000 {
        assert!(end.received_at.duration_since(anchor) < Duration::from_millis(990));
    }
    assert!(
        requests
            .iter()
            .any(|r| r.path == "/api/v1/worker/heartbeat")
    );
}

fn unavailable() -> FakeReply {
    FakeReply::error(503, "dependency_unavailable", "Try again.")
}

#[tokio::test]
async fn periodic_503_before_first_renewal_caps_a_long_envelope() {
    outage(LONG_LEASE_MS, 0, Some(unavailable())).await;
}

#[tokio::test]
async fn periodic_503_after_a_success_uses_the_last_renewal() {
    outage(LONG_LEASE_MS, 1, Some(unavailable())).await;
}

#[tokio::test]
async fn ordinary_lease_keeps_its_full_window_during_a_503() {
    outage(1_000, 0, Some(unavailable())).await;
}

#[tokio::test]
async fn earlier_envelope_expiry_limits_the_registered_lease() {
    outage(600, 0, Some(unavailable())).await;
}

#[tokio::test]
async fn an_in_flight_renewal_is_bounded_by_the_current_lease() {
    outage(1_000, 0, None).await;
}

#[tokio::test]
async fn another_lease_cannot_extend_the_current_deadline() {
    let reply = FakeReply::json(
        200,
        &LeaseExtendResponse {
            lease_id: id_lease(0xe2),
            expires_at: Timestamp::from_unix_millis(timestamp_now().unix_millis() + LONG_LEASE_MS)
                .unwrap(),
        },
    );
    outage(1_000, 0, Some(reply)).await;
}

#[tokio::test]
async fn expired_initial_window_never_starts_a_handler() {
    let server = FakeWorkerServer::start().await;
    let fixture = RuntimeFixture::new("expired-at-claim");
    let mut stale = sample_envelope(id_command(1), id_lease(1), LONG_LEASE_MS);
    stale.issued_at = Timestamp::from_unix_millis(timestamp_now().unix_millis() - 2_000).unwrap();
    server.push_command(stale);
    server.push_command(sample_envelope(id_command(2), id_lease(2), 1_000));
    let handler = Arc::new(ScriptedHandler::new(success_result()));
    let captured = Arc::clone(&handler.captured);
    let runtime = WorkerRuntime::new(fixture.config(server.base_url()), handler).unwrap();
    let shutdown = Cancellation::new();
    let worker = tokio::spawn(runtime.run_with_shutdown(shutdown.clone()));
    assert!(
        server
            .wait_for(Duration::from_secs(5), |state| {
                state
                    .results
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|(id, _)| *id == id_command(2))
            })
            .await
    );
    shutdown.cancel(CommandCancelReason::Shutdown);
    worker.await.unwrap().unwrap();
    assert_eq!(captured.lock().unwrap().len(), 1);
    assert_eq!(server.result_attempts().len(), 1);
    assert!(
        !server
            .requests()
            .iter()
            .any(|r| r.path.contains(&id_command(1).to_string()))
    );
}

#[tokio::test]
async fn skewed_clock_does_not_restart_the_ttl_on_claim_delivery() {
    delayed_claim(60_000).await;
}

#[tokio::test]
async fn skewed_clock_ahead_of_the_server_only_runs_the_live_claim() {
    delayed_claim(-60_000).await;
}

async fn delayed_claim(offset_ms: i64) {
    let server = FakeWorkerServer::start().await;
    server
        .state
        .server_ahead_ms
        .store(offset_ms, Ordering::SeqCst);
    server.state.claim_delay_ms.store(650, Ordering::SeqCst);
    let fixture = RuntimeFixture::new("slow-claim");
    // The first claim expires in transit. A later one still has 350 ms to run.
    server.push_command(sample_envelope(id_command(1), id_lease(1), 400));
    server.push_command(sample_envelope(id_command(2), id_lease(2), LONG_LEASE_MS));
    let handler = Arc::new(ScriptedHandler::new(success_result()));
    let captured = Arc::clone(&handler.captured);
    let runtime = WorkerRuntime::new(fixture.config(server.base_url()), handler).unwrap();
    let shutdown = Cancellation::new();
    let worker = tokio::spawn(runtime.run_with_shutdown(shutdown.clone()));
    assert!(
        server
            .wait_for(Duration::from_secs(5), |s| {
                s.results
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|(id, _)| *id == id_command(2))
            })
            .await
    );
    shutdown.cancel(CommandCancelReason::Shutdown);
    worker.await.unwrap().unwrap();
    assert_eq!(captured.lock().unwrap().len(), 1);
    let attempts = server.result_attempts();
    assert_eq!(attempts.len(), 1);
    assert_eq!(attempts[0].0, id_command(2));
    assert_eq!(attempts[0].1.status, CommandResultStatus::Succeeded);
}

#[tokio::test]
async fn claim_processing_before_issue_does_not_consume_a_synchronized_lease() {
    let server = FakeWorkerServer::start().await;
    server
        .state
        .claim_processing_ms
        .store(650, Ordering::SeqCst);
    let fixture = RuntimeFixture::new("claim-processing");
    let runtime = WorkerRuntime::new(
        fixture.config(server.base_url()),
        Arc::new(ScriptedHandler::new(success_result())),
    )
    .unwrap();
    server.push_command(sample_envelope(id_command(1), id_lease(1), 400));
    let shutdown = Cancellation::new();
    let worker = tokio::spawn(runtime.run_with_shutdown(shutdown.clone()));
    let delivered = server
        .wait_for(Duration::from_secs(3), |s| {
            !s.results.lock().unwrap().is_empty()
        })
        .await;
    shutdown.cancel(CommandCancelReason::Shutdown);
    worker.await.unwrap().unwrap();
    assert!(
        delivered,
        "the server issued a fresh lease after processing the claim"
    );
    let attempts = server.result_attempts();
    assert_eq!(attempts.len(), 1);
    assert_eq!(attempts[0].0, id_command(1));
    assert_eq!(attempts[0].1.status, CommandResultStatus::Succeeded);
}

#[tokio::test]
async fn skewed_clock_counts_periodic_response_transport_against_the_lease() {
    delayed_renewal(false, 60_000).await;
}

#[tokio::test]
async fn skewed_clock_counts_phase_response_transport_against_the_lease() {
    delayed_renewal(true, 60_000).await;
}

#[tokio::test]
async fn skewed_clock_ahead_of_the_server_keeps_a_phase_extension() {
    delayed_renewal(true, -60_000).await;
}

async fn delayed_renewal(phase: bool, offset_ms: i64) {
    struct Probe(bool);
    impl CommandHandler for Probe {
        fn handle(&self, context: CommandContext) -> HandlerFuture<'_> {
            Box::pin(async move {
                if self.0 {
                    tokio::time::sleep(Duration::from_millis(225)).await;
                    context
                        .phase_budget_gate
                        .as_ref()
                        .unwrap()
                        .authorize_phase("reviewer")
                        .await
                        .expect("live phase renewal");
                }
                context.cancellation.cancelled().await;
                success_result()
            })
        }
    }

    let server = FakeWorkerServer::start().await;
    server
        .state
        .server_ahead_ms
        .store(offset_ms, Ordering::SeqCst);
    *server.state.periodic_fault.lock().unwrap() = Some((usize::from(!phase), unavailable()));
    let delay = if phase {
        &server.state.phase_delay_ms
    } else {
        &server.state.periodic_delay_ms
    };
    delay.store(350, Ordering::SeqCst);
    let fixture = RuntimeFixture::new("slow-renewal");
    let runtime =
        WorkerRuntime::new(fixture.config(server.base_url()), Arc::new(Probe(phase))).unwrap();
    server.push_command(sample_envelope(id_command(1), id_lease(1), LONG_LEASE_MS));
    let shutdown = Cancellation::new();
    let worker = tokio::spawn(runtime.run_with_shutdown(shutdown.clone()));
    assert!(
        server
            .wait_for(Duration::from_secs(4), |s| !s
                .results
                .lock()
                .unwrap()
                .is_empty())
            .await
    );
    shutdown.cancel(CommandCancelReason::Shutdown);
    worker.await.unwrap().unwrap();
    let requests = server.requests();
    let suffix = if phase {
        "heartbeat?phase=reviewer"
    } else {
        "heartbeat"
    };
    let renewal = requests
        .iter()
        .find(|r| r.path.contains("/leases/") && r.path.ends_with(suffix))
        .unwrap();
    let result = requests
        .iter()
        .find(|r| r.path.ends_with("/result"))
        .unwrap();
    let elapsed = result.received_at.duration_since(renewal.received_at);
    assert!(
        elapsed >= Duration::from_millis(990),
        "lost a valid extension: {elapsed:?}"
    );
    assert!(
        elapsed < Duration::from_millis(1_200),
        "restarted the clock on delivery: {elapsed:?}"
    );
    let attempts = server.result_attempts();
    assert_eq!(attempts.len(), 1);
    assert_eq!(attempts[0].1.status, CommandResultStatus::Cancelled);
    assert_eq!(attempts[0].1.error.as_ref().unwrap().code, "lease_lost");
    assert_eq!(attempts[0].1.usage.unwrap().cost_micros, 5);
}

#[tokio::test]
async fn authorized_phase_renews_the_same_window_during_periodic_outage() {
    phase_renewal(false).await;
}

#[tokio::test]
async fn delayed_periodic_response_cannot_shorten_a_newer_phase_renewal() {
    phase_renewal(true).await;
}

#[tokio::test]
async fn phase_extension_keeps_a_newer_periodic_ack_in_flight() {
    across_initial_deadline(None).await;
}

#[tokio::test]
async fn phase_extension_keeps_a_delayed_periodic_revocation_in_flight() {
    across_initial_deadline(Some(FakeReply::error(401, "invalid_token", "Revoked."))).await;
}

#[tokio::test]
async fn phase_extension_keeps_a_delayed_periodic_lease_loss_in_flight() {
    across_initial_deadline(Some(FakeReply::error(409, "lease_lost", "Lost."))).await;
}

#[tokio::test]
async fn phase_extension_keeps_its_deadline_during_a_delayed_periodic_outage() {
    across_initial_deadline(Some(unavailable())).await;
}

async fn across_initial_deadline(rejection: Option<FakeReply>) {
    struct Probe(Arc<FakeState>);
    impl CommandHandler for Probe {
        fn handle(&self, context: CommandContext) -> HandlerFuture<'_> {
            Box::pin(async move {
                self.0.periodic_ready.notified().await;
                // The first periodic request has selected its response; all later ones fail.
                *self.0.periodic_fault.lock().unwrap() = Some((0, unavailable()));
                context
                    .phase_budget_gate
                    .as_ref()
                    .unwrap()
                    .authorize_phase("reviewer")
                    .await
                    .expect("phase extended the lease");
                context.cancellation.cancelled().await;
                success_result()
            })
        }
    }

    let server = FakeWorkerServer::start().await;
    let status = rejection.as_ref().map_or(200, |reply| reply.status);
    *server.state.periodic_fault.lock().unwrap() = rejection.map(|error| (0, error));
    // At ~500 ms the phase renews to ~1500 ms. The periodic request is
    // processed at ~850 ms and reaches the worker at ~1200 ms, after the
    // original deadline but well inside the phase extension.
    server
        .state
        .first_periodic_processing_ms
        .store(350, Ordering::SeqCst);
    server.state.periodic_delay_ms.store(350, Ordering::SeqCst);
    let fixture = RuntimeFixture::new("in-flight-extension");
    let runtime = WorkerRuntime::new(
        fixture.config(server.base_url()),
        Arc::new(Probe(server.state.clone())),
    )
    .unwrap();
    let shutdown = Cancellation::new();
    let issued = Instant::now();
    server.push_command(sample_envelope(id_command(1), id_lease(1), 1_000));
    let worker = tokio::spawn(runtime.run_with_shutdown(shutdown.clone()));
    let finished = server
        .wait_for(Duration::from_secs(4), |state| {
            worker.is_finished() || !state.results.lock().unwrap().is_empty()
        })
        .await;
    let requests = server.requests();
    shutdown.cancel(CommandCancelReason::Shutdown);
    let outcome = worker.await.unwrap();
    assert!(finished);
    let phase = requests
        .iter()
        .find(|r| r.path.ends_with("?phase=reviewer"))
        .unwrap();
    assert!(phase.received_at.duration_since(issued) < Duration::from_secs(1));
    let path = format!("/api/v1/worker/leases/{}/heartbeat", id_lease(1));
    let mut periodic = requests.iter().filter(|r| r.path == path);
    let initial = periodic.next().unwrap();
    if let Some(retry) = periodic.next() {
        assert!(
            retry.received_at.duration_since(initial.received_at) >= Duration::from_millis(700),
            "an older local timer must not restart an in-flight POST"
        );
    }
    if status == 401 {
        assert!(matches!(outcome, Err(RuntimeError::Auth(_))));
        assert!(server.result_attempts().is_empty());
    } else {
        outcome.unwrap();
        let result = requests
            .iter()
            .find(|r| r.path.ends_with("/result"))
            .unwrap();
        let elapsed = result.received_at.duration_since(phase.received_at);
        if status == 409 {
            assert!(result.received_at.duration_since(issued) >= Duration::from_secs(1));
            assert!(
                elapsed < Duration::from_millis(990),
                "lease loss must interrupt the phase extension"
            );
        } else if status == 503 {
            assert!(elapsed >= Duration::from_millis(990));
            assert!(elapsed < Duration::from_millis(1_200));
        } else {
            assert!(
                elapsed >= Duration::from_millis(1_200),
                "the worker discarded the later periodic acknowledgement"
            );
        }
        let attempts = server.result_attempts();
        assert_eq!(attempts.len(), 1);
        assert_eq!(attempts[0].1.status, CommandResultStatus::Cancelled);
        assert_eq!(attempts[0].1.error.as_ref().unwrap().code, "lease_lost");
        assert_eq!(attempts[0].1.usage.unwrap().cost_micros, 5);
    }
}

#[tokio::test]
async fn periodic_success_extends_the_command_but_not_an_in_flight_phase() {
    pending_phase(None).await;
}

#[tokio::test]
async fn periodic_lease_loss_interrupts_an_in_flight_phase() {
    pending_phase(Some(CommandCancelReason::LeaseLost)).await;
}

#[tokio::test]
async fn periodic_revocation_interrupts_an_in_flight_phase_without_delivery() {
    pending_phase(Some(CommandCancelReason::Revocation)).await;
}

async fn pending_phase(rejection: Option<CommandCancelReason>) {
    struct Probe {
        issued: Instant,
        rejection: Option<CommandCancelReason>,
        completed: AtomicBool,
    }
    impl CommandHandler for Probe {
        fn handle(&self, context: CommandContext) -> HandlerFuture<'_> {
            Box::pin(async move {
                let gate = context.phase_budget_gate.as_ref().unwrap();
                let outcome = gate.authorize_phase("reviewer").await;
                if let Some(reason) = self.rejection {
                    assert_eq!(outcome, Err(PhaseAuthorizationError::Cancelled));
                    assert_eq!(context.cancellation.reason(), Some(reason));
                } else {
                    // The first periodic acknowledgement keeps the command live,
                    // but the pending phase still owns its original deadline.
                    assert_eq!(outcome, Err(PhaseAuthorizationError::Unavailable));
                    assert!(self.issued.elapsed() >= Duration::from_millis(990));
                    assert_eq!(context.cancellation.reason(), None);
                    context.cancellation.cancelled().await;
                    assert_eq!(
                        context.cancellation.reason(),
                        Some(CommandCancelReason::LeaseLost)
                    );
                }
                // Simulate a handler racing cancellation during its final drain.
                assert_eq!(
                    gate.authorize_phase("agent").await,
                    Err(PhaseAuthorizationError::Cancelled)
                );
                context.events.emit_log("info", "after cancellation").await;
                self.completed.store(true, Ordering::SeqCst);
                success_result()
            })
        }
    }

    let server = FakeWorkerServer::start().await;
    server.state.hold_reviewer.store(true, Ordering::SeqCst);
    *server.state.periodic_fault.lock().unwrap() = Some(match rejection {
        None => (1, unavailable()),
        Some(CommandCancelReason::Revocation) => {
            (0, FakeReply::error(401, "invalid_token", "Revoked."))
        }
        Some(CommandCancelReason::LeaseLost) => (0, FakeReply::error(409, "lease_lost", "Lost.")),
        _ => unreachable!(),
    });
    let fixture = RuntimeFixture::new("pending-phase");
    let probe = Arc::new(Probe {
        issued: Instant::now(),
        rejection,
        completed: AtomicBool::new(false),
    });
    let runtime = WorkerRuntime::new(fixture.config(server.base_url()), probe.clone()).unwrap();
    let shutdown = Cancellation::new();
    server.push_command(sample_envelope(id_command(1), id_lease(1), 1_000));
    let worker = tokio::spawn(runtime.run_with_shutdown(shutdown.clone()));
    assert!(
        server
            .wait_for(Duration::from_secs(3), |state| {
                worker.is_finished() || !state.results.lock().unwrap().is_empty()
            })
            .await
    );
    shutdown.cancel(CommandCancelReason::Shutdown);
    let outcome = worker.await.unwrap();
    assert!(probe.completed.load(Ordering::SeqCst));
    let requests = server.requests();
    let path = format!("/api/v1/worker/leases/{}/heartbeat", id_lease(1));
    let phases: Vec<_> = requests
        .iter()
        .filter(|r| r.path.contains("?phase="))
        .collect();
    assert_eq!(phases.len(), 1);
    assert_eq!(phases[0].path, format!("{path}?phase=reviewer"));
    let periodic = requests.iter().find(|r| r.path == path).unwrap();
    assert!(phases[0].received_at < periodic.received_at);
    assert!(!requests.iter().any(|r| r.path.ends_with("/events")));
    let attempts = server.result_attempts();
    if rejection == Some(CommandCancelReason::Revocation) {
        assert!(matches!(outcome, Err(RuntimeError::Auth(_))));
        assert!(!requests.iter().any(|r| r.path.ends_with("/result")));
    } else {
        outcome.unwrap();
        assert_eq!(attempts.len(), 1);
        assert_eq!(attempts[0].1.status, CommandResultStatus::Cancelled);
        assert_eq!(attempts[0].1.error.as_ref().unwrap().code, "lease_lost");
        assert_eq!(attempts[0].1.usage.unwrap().cost_micros, 5);
        if rejection.is_none() {
            let result = requests
                .iter()
                .find(|r| r.path.ends_with("/result"))
                .unwrap();
            assert!(
                result.received_at.duration_since(periodic.received_at)
                    >= Duration::from_millis(990)
            );
        }
    }
}

async fn phase_renewal(overlap: bool) {
    struct Authorize(Option<Arc<FakeState>>);
    impl CommandHandler for Authorize {
        fn handle(&self, context: CommandContext) -> HandlerFuture<'_> {
            Box::pin(async move {
                if let Some(state) = &self.0 {
                    state.periodic_ready.notified().await;
                    tokio::time::sleep(Duration::from_millis(125)).await;
                } else {
                    tokio::time::sleep(Duration::from_millis(450)).await;
                }
                context
                    .phase_budget_gate
                    .as_ref()
                    .unwrap()
                    .authorize_phase("reviewer")
                    .await
                    .expect("reviewer renewal");
                context.cancellation.cancelled().await;
                success_result()
            })
        }
    }

    let server = FakeWorkerServer::start().await;
    *server.state.periodic_fault.lock().unwrap() = Some((usize::from(overlap), unavailable()));
    if overlap {
        server.state.periodic_delay_ms.store(310, Ordering::SeqCst);
    }
    let fixture = RuntimeFixture::new("lease-phase");
    let handler = Authorize(overlap.then(|| Arc::clone(&server.state)));
    let runtime = WorkerRuntime::new(fixture.config(server.base_url()), Arc::new(handler)).unwrap();
    let shutdown = Cancellation::new();
    server.push_command(sample_envelope(id_command(1), id_lease(1), 1_000));
    let worker = tokio::spawn(runtime.run_with_shutdown(shutdown.clone()));
    assert!(
        server
            .wait_for(Duration::from_secs(4), |state| {
                !state.results.lock().unwrap().is_empty()
            })
            .await
    );
    let requests = server.requests();
    shutdown.cancel(CommandCancelReason::Shutdown);
    worker.await.unwrap().unwrap();
    let phase = requests
        .iter()
        .find(|r| r.path.ends_with("?phase=reviewer"))
        .unwrap();
    let result = requests
        .iter()
        .find(|r| r.path.ends_with("/result"))
        .unwrap();
    assert!(result.received_at.duration_since(phase.received_at) >= Duration::from_millis(990));
    assert_eq!(server.results().len(), 1);
    assert_eq!(server.results()[0].1.status, CommandResultStatus::Cancelled);
    assert_eq!(
        server.results()[0].1.error.as_ref().unwrap().code,
        "lease_lost"
    );
}
