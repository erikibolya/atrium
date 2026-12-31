use super::{Managed, TestEnv, fixture, managed, now_ts, private_root};
use atrium_contracts::domain::ProtocolFailureClass;
use atrium_contracts::ids::{CommandId, LeaseId, ProjectId, WorkerId};
use atrium_contracts::time::Timestamp;
use atrium_contracts::updates::{PlatformExpectation, UpdateJobStatus};
use atrium_contracts::worker::{CommandEnvelope, CommandPayload, WORKER_PROTOCOL_VERSION};
use atrium_worker::runtime::{
    Cancellation, CommandContext, CommandHandler, EventSink, UnavailableExecutorHandler,
};
use atrium_worker::update::bridge::LatestUpdateDispatch;
use atrium_worker::update::{UpdateAwareExecutor, WorkerBuildProfile};
use std::sync::Arc;

fn untouched(job: &Managed) {
    let root = job.bridge.update_root();
    assert!(!root.join("pending").exists());
    assert!(!root.join("current").exists());
    assert!(!root.join(format!("restart-{}", &job.pin[7..])).exists());
    assert_eq!(root.read_dir().unwrap().count(), 0);
    assert_eq!(*job.drain.calls.lock().unwrap(), 0);
    assert_eq!(job.fetcher.calls(), 0);
    assert!(job.restart.plans.lock().unwrap().is_empty());
}

#[test]
fn direct_execution_cannot_consume_a_managed_approval() {
    let env = TestEnv::new();
    private_root(&env);
    let job = managed(&env, fixture(&env), "9.0.0");
    let report = job.bridge.executor().execute(&job.dispatch, now_ts());
    assert!(!report.succeeded(), "{report:?}");
    assert_eq!(report.error_code(), Some("managed_runtime_required"));
    assert_eq!(report.events, [UpdateJobStatus::Failed]);
    assert!(!report.drained && !report.restart_scheduled);
    assert!(report.restart_exit_code.is_none());
    untouched(&job);
}

#[tokio::test]
async fn legacy_command_cannot_consume_a_managed_approval() {
    let env = TestEnv::new();
    private_root(&env);
    let job = managed(&env, fixture(&env), "9.0.0");
    let provider = Arc::new(LatestUpdateDispatch::default());
    provider.store(job.dispatch.clone());
    let handler = UpdateAwareExecutor::new(
        Arc::new(UnavailableExecutorHandler),
        WorkerBuildProfile::current(vec![]),
        PlatformExpectation::default(),
        job.bridge.executor(),
        provider,
        Arc::new(now_ts),
    );
    let payload = CommandPayload::WorkerUpdate(job.dispatch.payload.clone());
    let issued_at = now_ts();
    let expires_at = Timestamp::from_unix_millis(issued_at.unix_millis() + 60_000).unwrap();
    let (events, mut receiver) =
        EventSink::channel(atrium_core::redaction::RedactionConfig::default());
    let context = CommandContext {
        command: Arc::new(CommandEnvelope {
            protocol_version: WORKER_PROTOCOL_VERSION,
            command_id: CommandId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10").unwrap(),
            idempotency_key: "p309:managed".into(),
            attempt: 1,
            kind: payload.kind(),
            lease_id: LeaseId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e11").unwrap(),
            lease_token: "TEST_p309_lease_token".into(),
            project_id: ProjectId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00").unwrap(),
            task_id: None,
            run_id: None,
            issued_at,
            expires_at,
            payload,
        }),
        worker_id: WorkerId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e0d").unwrap(),
        lease_expires_at: expires_at,
        events,
        cancellation: Cancellation::new(),
        services: env.services(),
        phase_budget_gate: None,
    };
    let result = handler.handle(context).await;
    untouched(&job);
    assert!(result.result.is_none());
    let failure = result.error.unwrap();
    assert_eq!(failure.code, "managed_runtime_required");
    assert_eq!(failure.classification, ProtocolFailureClass::Infrastructure);
    assert!(!failure.retryable);
    assert!(receiver.try_recv().is_err());
}
