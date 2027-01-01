//! A retry can wake before the lease timer runs on a busy executor. Exercise
//! the real delivery code with no renewal task to propagate cancellation.
#![allow(clippy::too_many_lines, clippy::similar_names, clippy::assert_is_empty)]

use crate as atrium_worker;

include!("../../tests/p2_02_worker_runtime/fixture.rs");

#[tokio::test]
async fn expired_event_retry_stops_before_another_post() {
    expire_during_backoff(Delivery::Event).await;
}

#[tokio::test]
async fn expired_result_retry_delivers_only_cancelled_usage() {
    expire_during_backoff(Delivery::Usage).await;
}

#[tokio::test]
async fn expired_result_retry_without_usage_stops_before_another_post() {
    expire_during_backoff(Delivery::NoUsage).await;
}

enum Delivery {
    Event,
    Usage,
    NoUsage,
}

async fn expire_during_backoff(delivery: Delivery) {
    let server = FakeWorkerServer::start().await;
    let fixture = RuntimeFixture::new("deadline-on-retry");
    let client = WorkerRuntime::new(
        fixture.config(server.base_url()),
        Arc::new(ScriptedHandler::new(success_result())),
    )
    .unwrap()
    .client;
    let state = Arc::new(super::SharedState::default());
    let cancel = Cancellation::new();
    let shutdown = Cancellation::new();
    let command = sample_envelope(id_command(1), id_lease(1), 1_000);
    let id = command.command_id;
    let lease = command.lease_id;
    let now = timestamp_now();
    state.active.lock().unwrap().insert(
        id,
        super::ActiveCommand {
            lease_id: lease,
            lease_deadline: tokio::time::Instant::now() + Duration::from_secs(1),
            started_at: now,
            progress: 0.0,
            cancellation: cancel.clone(),
        },
    );
    server
        .state
        .event_failures_remaining
        .store(1, Ordering::SeqCst);
    server.set_result_failures(1);
    let send = async {
        if matches!(delivery, Delivery::Event) {
            let (sink, mut rx) =
                super::EventSink::channel(atrium_core::redaction::RedactionConfig::default());
            sink.emit_log("info", "before expiry").await;
            let mut events = vec![rx.recv().await.unwrap()];
            super::flush_event_batch(
                &client,
                id,
                id_worker(),
                lease,
                LEASE_TOKEN,
                &mut events,
                &cancel,
                &state,
                &shutdown,
            )
            .await;
        } else {
            let mut result = success_result();
            if matches!(delivery, Delivery::NoUsage) {
                result.usage = None;
                let Some(CommandResultPayload::RunTask(run)) = &mut result.result else {
                    panic!()
                };
                run.agent = None;
                run.reviewer = None;
            }
            let request = super::build_result_request(&command, id_worker(), now, now, result);
            super::submit_result_with_retry(&client, id, request, &cancel, &state, &shutdown).await;
        }
    };
    let expire = async {
        assert!(
            server
                .wait_for(Duration::from_secs(3), |s| {
                    s.event_attempts.load(Ordering::SeqCst) == 1
                        || !s.result_attempts.lock().unwrap().is_empty()
                })
                .await
        );
        state
            .active
            .lock()
            .unwrap()
            .get_mut(&id)
            .unwrap()
            .lease_deadline = tokio::time::Instant::now();
    };
    tokio::join!(send, expire);
    if matches!(delivery, Delivery::Event) {
        assert_eq!(server.state.event_attempts.load(Ordering::SeqCst), 1);
        assert!(server.state.event_batches.lock().unwrap().is_empty());
    } else if matches!(delivery, Delivery::NoUsage) {
        assert_eq!(server.result_attempts().len(), 1);
        assert!(server.results().is_empty());
    } else {
        assert_eq!(server.result_attempts().len(), 2);
        assert_eq!(
            server.result_attempts()[0].1.status,
            CommandResultStatus::Succeeded
        );
        assert_eq!(server.results().len(), 1);
        let result = &server.results()[0].1;
        assert_eq!(result.status, CommandResultStatus::Cancelled);
        assert_eq!(result.error.as_ref().unwrap().code, "lease_lost");
        assert_eq!(result.usage.unwrap().cost_micros, 5);
    }
    assert_eq!(cancel.reason(), Some(CommandCancelReason::LeaseLost));
}

#[derive(Clone, Copy)]
enum HandlerExit {
    BeforePoll,
    PanicInHandle,
    PanicInPoll,
    Pending,
    Flush,
    ResultRetry,
    RetainUntilDrop,
    Replace,
}

struct CleanupHandler {
    exit: HandlerExit,
    started: tokio::sync::mpsc::UnboundedSender<CommandContext>,
}

impl CommandHandler for CleanupHandler {
    fn handle(&self, context: CommandContext) -> HandlerFuture<'_> {
        if matches!(self.exit, HandlerExit::RetainUntilDrop) {
            return Box::pin(std::future::poll_fn(move |_| {
                assert!(!context.events.sender.is_closed());
                std::task::Poll::Ready(success_result())
            }));
        }
        let cancel = context.cancellation.clone();
        self.started.send(context).unwrap();
        match self.exit {
            HandlerExit::PanicInHandle => panic!("synchronous handler panic"),
            HandlerExit::PanicInPoll => Box::pin(async {
                tokio::task::yield_now().await;
                panic!("handler future panic")
            }),
            HandlerExit::Flush | HandlerExit::ResultRetry => {
                Box::pin(std::future::ready(success_result()))
            }
            HandlerExit::Replace => Box::pin(async move {
                cancel.cancelled().await;
                CommandExecutionResult::cancelled(None)
            }),
            _ => Box::pin(std::future::pending()),
        }
    }
}

async fn check_cleanup(exit: HandlerExit) {
    use tokio::time::timeout;

    let limit = Duration::from_secs(3);
    let server = FakeWorkerServer::start().await;
    let fixture = RuntimeFixture::new("command-cleanup");
    let (started, mut contexts) = tokio::sync::mpsc::unbounded_channel();
    let runtime = WorkerRuntime::new(
        fixture.config(server.base_url()),
        Arc::new(CleanupHandler { exit, started }),
    )
    .unwrap();
    let state = Arc::new(super::SharedState::default());
    let shutdown = Cancellation::new();
    let mut tasks = tokio::task::JoinSet::new();
    let id = id_command(1);
    if matches!(exit, HandlerExit::ResultRetry) {
        server.set_result_failures(usize::MAX);
    }
    server.push_command(sample_envelope(id, id_lease(1), 30_000));
    assert!(matches!(
        runtime
            .claim_once(id_worker(), 0, &mut tasks, &state, &shutdown, 30_000)
            .await,
        super::ClaimLoopAction::Claimed
    ));
    // On the current-thread runtime spawn cannot poll until we yield.
    let token = state.active.lock().unwrap()[&id].cancellation.clone();
    if matches!(exit, HandlerExit::BeforePoll) {
        tasks.abort_all();
        let joined = timeout(limit, tasks.join_next()).await.unwrap().unwrap();
        assert!(joined.unwrap_err().is_cancelled());
        assert!(contexts.try_recv().is_err());
        assert_eq!(state.active_count(), 0);
        assert!(token.is_cancelled());
        return;
    }
    if matches!(exit, HandlerExit::RetainUntilDrop) {
        timeout(limit, tasks.join_next())
            .await
            .expect("event flush waited on the completed handler")
            .unwrap()
            .unwrap();
        assert_eq!(state.active_count(), 0);
        assert!(!token.is_cancelled());
        assert_eq!(server.results().len(), 1);
        assert_eq!(server.results()[0].1.status, CommandResultStatus::Succeeded);
        return;
    }

    // Keep an event sender and the phase gate alive beyond the command.
    let context = timeout(limit, contexts.recv()).await.unwrap().unwrap();
    let sender = (!matches!(exit, HandlerExit::ResultRetry)).then_some(context.events.sender);
    if matches!(exit, HandlerExit::Replace) {
        server.push_command(sample_envelope(id, id_lease(2), 30_000));
        assert!(matches!(
            runtime
                .claim_once(id_worker(), 1, &mut tasks, &state, &shutdown, 30_000)
                .await,
            super::ClaimLoopAction::Claimed
        ));
        token.cancel(CommandCancelReason::LeaseLost);
        timeout(limit, tasks.join_next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(state.active_count(), 1);
        assert_eq!(state.active_snapshot()[0].1.lease_id, id_lease(2));
        let replacement = timeout(limit, contexts.recv()).await.unwrap().unwrap();
        assert!(!replacement.cancellation.is_cancelled());
        timeout(limit, tasks.shutdown()).await.unwrap();
    } else {
        if matches!(exit, HandlerExit::ResultRetry) {
            assert!(
                server
                    .wait_for(limit, |s| !s.result_attempts.lock().unwrap().is_empty())
                    .await
            );
        }
        let abort = matches!(
            exit,
            HandlerExit::Pending | HandlerExit::Flush | HandlerExit::ResultRetry
        );
        if abort {
            tasks.abort_all();
        }
        let error = timeout(limit, tasks.join_next())
            .await
            .unwrap()
            .unwrap()
            .unwrap_err();
        assert_eq!(error.is_cancelled(), abort);
        assert_eq!(error.is_panic(), !abort);
    }
    assert_eq!(state.active_count(), 0);
    assert!(token.is_cancelled());
    assert!(!shutdown.is_cancelled());
    let gate = context.phase_budget_gate.unwrap();
    timeout(limit, async {
        if let Some(sender) = sender {
            sender.closed().await;
        }
        while Arc::strong_count(&gate) != 1 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("batcher or renewal still running");
    assert_eq!(
        timeout(limit, gate.authorize_phase("agent")).await.unwrap(),
        Err(super::PhaseAuthorizationError::Cancelled)
    );
    assert!(server.lease_renewals().is_empty());
    if matches!(exit, HandlerExit::ResultRetry) {
        assert!(server.results().is_empty());
    } else {
        assert!(server.result_attempts().is_empty());
    }
}

#[tokio::test]
async fn command_cleanup_abort_before_first_poll() {
    check_cleanup(HandlerExit::BeforePoll).await;
}

#[tokio::test]
async fn command_cleanup_synchronous_panic() {
    check_cleanup(HandlerExit::PanicInHandle).await;
}

#[tokio::test]
async fn command_cleanup_async_panic() {
    check_cleanup(HandlerExit::PanicInPoll).await;
}

#[tokio::test]
async fn command_cleanup_abort_during_handler() {
    check_cleanup(HandlerExit::Pending).await;
}

#[tokio::test]
async fn command_cleanup_abort_during_flush() {
    check_cleanup(HandlerExit::Flush).await;
}

#[tokio::test]
async fn command_cleanup_drops_completed_future_before_flush() {
    check_cleanup(HandlerExit::RetainUntilDrop).await;
}

#[tokio::test]
async fn command_cleanup_preserves_replacement_lease() {
    check_cleanup(HandlerExit::Replace).await;
}

#[tokio::test]
async fn command_cleanup_abort_during_result_retry() {
    check_cleanup(HandlerExit::ResultRetry).await;
}
