//! Exercised with a separate scripted RPC response, never events parsed from text.
#[path = "../p2_06_worker_support/mod.rs"]
pub mod fixture;
use atrium_contracts::domain::ReviewVerdict;
use atrium_contracts::worker::{
    CommandPayload, CommandResultPayload, CommandResultStatus, WorkerRunEvent,
};
use atrium_worker::{
    executor::AtriumExecutor,
    opencode::{FakeRuntime, FakeScript},
    runtime::Cancellation,
};
use serde_json::json;
use std::sync::Arc;

pub async fn exercise(
    mode: &str,
    kill: bool,
    role: &str,
    model: &str,
    project: &str,
    run: &str,
    decision: &str,
) -> Vec<WorkerRunEvent> {
    let env = fixture::TestEnv::new("modulator");
    env.init_repo(project);
    let services = env.services_with_extra_env(&[
        ("ATRIUM_WORKER_MODULATOR", mode),
        ("ATRIUM_WORKER_MODULATOR_KILL", if kill { "1" } else { "0" }),
    ]);
    let mut payload = fixture::run_task_payload(Some(&fixture::verify_ok_command()));
    payload.model = Some(model.into());
    payload.task.role_key = Some(role.into());
    let (mut context, mut receiver) = fixture::context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    Arc::make_mut(&mut context.command).project_id =
        atrium_contracts::ids::ProjectId::parse(project).unwrap();
    Arc::make_mut(&mut context.command).run_id =
        Some(atrium_contracts::ids::RunId::parse(run).unwrap());
    let output = json!({"output":{
        "run":run, "sessionID":"fake-ses-1",
        "rows":[{"guard":"anchor","version":1,"mode":mode,"decision":decision,"seq":1}]
    }})
    .to_string();
    let mut script =
        FakeScript::success("Implemented.\nTargeted checks: cargo test at_s15 -> PASS.")
            .with_text_event(output.clone())
            .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    script.model = Some(model.to_owned());
    script.modulator_rpc = (decision != "lost").then_some(output);
    let fake = Arc::new(
        FakeRuntime::with_scripts(vec![script, FakeScript::success(fixture::approve_json())])
            .with_version("2.5.1"),
    );
    let executor = AtriumExecutor::with_runtime(fake.clone());
    let (execution, events) = fixture::run_context(executor, context, &mut receiver).await;
    assert_eq!(
        execution.status,
        CommandResultStatus::Succeeded,
        "{:?}",
        execution.error
    );
    let Some(CommandResultPayload::RunTask(result)) = execution.result else {
        panic!()
    };
    assert!(result.failure.is_none());
    assert_eq!(result.verify.unwrap().exit_code, Some(0));
    assert_eq!(
        result.reviewer.unwrap().verdict,
        Some(ReviewVerdict::Approve)
    );
    assert_eq!(fake.recorded().prompts.len(), 2);
    events
}
