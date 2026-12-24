//! Exercised with a separate scripted RPC response, never events parsed from text.
mod at_s15_support;
use at_s15_support::fixture;

#[tokio::test]
async fn verify_existing_uses_only_the_reviewer_even_with_guard_enforcement_enabled() {
    use atrium_contracts::worker::{CommandPayload, CommandResultPayload, CommandResultStatus};
    use atrium_worker::{
        executor::AtriumExecutor,
        opencode::{FakeRuntime, FakeScript, OpenCodeRuntime},
        runtime::Cancellation,
    };
    use std::sync::Arc;
    let env = fixture::TestEnv::new("verify-existing-modulator");
    let repo = env.init_repo(fixture::PROJECT_ID);
    let task_branch = format!("atrium/task-{}", fixture::TASK_ID);
    env.fixture_git_ok(&repo, &["checkout", "-b", &task_branch]);
    let sha = env.commit_file(&repo, "implementation.txt", "existing\n", "prepared change");
    env.fixture_git_ok(&repo, &["checkout", "dev"]);
    let services = env.services_with_extra_env(&[("ATRIUM_WORKER_MODULATOR", "enforce")]);
    let mut payload = fixture::run_task_payload(Some(&fixture::verify_ok_command()));
    payload.verify_existing_sha = Some(sha.clone());
    payload.model = Some("deepseek/deepseek-flash".into());
    payload.reviewer_model = Some("openai/reviewer".into());
    let (context, mut rx) = fixture::context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let mut script = FakeScript::success(fixture::approve_json());
    script.model = Some("openai/reviewer".into());
    let runtime = Arc::new(FakeRuntime::new(script).with_version("2.5.1"));
    let fake = runtime.clone();
    let executor = AtriumExecutor::new(Arc::new(move |config, _| {
        assert!(
            config.modulator.is_none(),
            "plugin armed in a reviewer-only run"
        );
        Ok(fake.clone() as Arc<dyn OpenCodeRuntime>)
    }));
    let (execution, events) = fixture::run_context(executor, context, &mut rx).await;
    assert_eq!(
        execution.status,
        CommandResultStatus::Succeeded,
        "{:?}",
        execution.error
    );
    let Some(CommandResultPayload::RunTask(result)) = execution.result else {
        panic!("missing evidence")
    };
    assert_eq!(result.verify.unwrap().exit_code, Some(0));
    assert_eq!(result.head_commit, Some(sha.clone()));
    assert_eq!(runtime.recorded().prompts.len(), 1);
    assert_eq!(
        runtime.recorded().sessions[0].model.as_deref(),
        Some("openai/reviewer")
    );
    assert_eq!(runtime.recorded().aborts_before_rpc, [] as [usize; 0]);
    assert!(
        events
            .iter()
            .all(|e| e.payload["signal"] != "agent.modulator")
    );
    assert_eq!(env.head_of(&repo, &task_branch), sha);
}

#[tokio::test]
async fn legacy_model_label_cannot_activate_guards_for_another_assignment() {
    use atrium_contracts::worker::{CommandPayload, CommandResultStatus, RunTaskAgentConfig};
    use atrium_worker::{
        executor::AtriumExecutor,
        opencode::{FakeRuntime, FakeScript, OpenCodeRuntime},
        runtime::Cancellation,
    };
    use std::sync::Arc;
    let flash = "deepseek/deepseek-flash";
    for (model, name, role, escalation) in [
        ("other/builder", "programmer", "programmer", None),
        (flash, "plan", "programmer", None),
        (flash, "programmer", "qa", None),
        (flash, "programmer", "programmer", Some("other/stronger")),
    ] {
        let env = fixture::TestEnv::new("guard-selection");
        env.init_repo(fixture::PROJECT_ID);
        let services = env.services_with_extra_env(&[("ATRIUM_WORKER_MODULATOR", "enforce")]);
        let mut payload = fixture::run_task_payload(Some(&fixture::verify_ok_command()));
        payload.model = Some(flash.into());
        payload.task.model = escalation.map(str::to_owned);
        payload.implementation = Some(RunTaskAgentConfig {
            agent_id: None,
            agent_name: Some(name.into()),
            role_key: Some(role.into()),
            model: Some(model.into()),
            model_source: None,
        });
        let (context, mut rx) = fixture::context_for(
            &services,
            CommandPayload::RunTask(payload),
            Cancellation::new(),
        );
        let mut script = FakeScript::success("Done.\nTargeted checks: local -> PASS.");
        script.model = Some(escalation.unwrap_or(model).into());
        let runtime = Arc::new(
            FakeRuntime::with_scripts(vec![script, FakeScript::success(fixture::approve_json())])
                .with_version("2.5.1"),
        );
        let fake = runtime.clone();
        let executor = AtriumExecutor::new(Arc::new(move |config, _| {
            assert!(
                config.modulator.is_none(),
                "plugin armed for {model}/{name}/{role}"
            );
            Ok(fake.clone() as Arc<dyn OpenCodeRuntime>)
        }));
        let (result, _) = fixture::run_context(executor, context, &mut rx).await;
        assert_eq!(
            result.status,
            CommandResultStatus::Succeeded,
            "{:?}",
            result.error
        );
        assert_eq!(runtime.recorded().aborts_before_rpc, Vec::<usize>::new());
    }
}

#[tokio::test]
async fn modes_and_kill_switch_preserve_verify_review() {
    for (mode, kill, role, model, decision, count) in [
        (
            "enforce",
            false,
            "programmer",
            "deepseek/deepseek-flash",
            "acted",
            1,
        ),
        (
            "shadow",
            false,
            "programmer",
            "deepseek/deepseek-flash",
            "wouldHaveFired",
            1,
        ),
        (
            "enforce",
            true,
            "programmer",
            "deepseek/deepseek-flash",
            "acted",
            0,
        ),
        (
            "enforce",
            false,
            "programmer",
            "deepseek/deepseek-flash",
            "lost",
            0,
        ),
        (
            "enforce",
            false,
            "qa",
            "deepseek/deepseek-flash",
            "acted",
            0,
        ),
        (
            "enforce",
            false,
            "programmer",
            "deepseek/deepseek-flash#default",
            "acted",
            0,
        ),
        (
            "off",
            false,
            "programmer",
            "deepseek/deepseek-flash",
            "acted",
            0,
        ),
    ] {
        let events: Vec<_> = at_s15_support::exercise(
            mode,
            kill,
            role,
            model,
            fixture::PROJECT_ID,
            fixture::RUN_ID,
            decision,
        )
        .await
        .into_iter()
        .filter(|e| e.payload["signal"] == "agent.modulator")
        .collect();
        assert_eq!(events.len(), count, "{mode}/{role}/{model}");
        if count > 0 {
            assert_eq!(events[0].payload["decision"], decision);
        }
    }
}

#[tokio::test]
async fn missing_rpc_preserves_failure_class_and_attempt_policy() {
    use atrium_contracts::{domain::ProtocolFailureClass, worker::CommandPayload};
    use atrium_worker::{
        executor::AtriumExecutor,
        opencode::{FakeRuntime, FakeScript, OpenCodeError},
        runtime::Cancellation,
    };
    use std::{sync::Arc, time::Duration};
    for infrastructure in [true, false] {
        let env = fixture::TestEnv::new("missing-rpc");
        env.init_repo(fixture::PROJECT_ID);
        let services = env.services_with_extra_env(&[("ATRIUM_WORKER_MODULATOR", "enforce")]);
        let mut payload = fixture::run_task_payload(Some(&fixture::verify_ok_command()));
        payload.model = Some("deepseek/deepseek-flash".into());
        let (context, mut rx) = fixture::context_for(
            &services,
            CommandPayload::RunTask(payload),
            Cancellation::new(),
        );
        let mut script = FakeScript::failed("ProviderError", "rejected");
        script.model = Some("deepseek/deepseek-flash".into());
        if infrastructure {
            script.rpc_delay = Duration::from_secs(60);
            script.stream_error = Some(OpenCodeError::timeout(
                "event stream",
                Duration::from_secs(1),
            ));
        }
        let runtime = Arc::new(FakeRuntime::new(script).with_version("2.5.1"));
        let (result, events) = tokio::time::timeout(
            Duration::from_secs(30),
            fixture::run_context(
                AtriumExecutor::with_runtime(runtime.clone()),
                context,
                &mut rx,
            ),
        )
        .await
        .expect("stalled telemetry must be bounded");
        let error = result.error.unwrap();
        if infrastructure {
            assert_eq!(runtime.recorded().aborts_before_rpc, [1]);
            assert_eq!(runtime.recorded().aborts.len(), 1);
            assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
            assert_eq!(error.code, "opencode_timeout");
            assert!(error.retryable);
        } else {
            assert_eq!(error.classification, ProtocolFailureClass::Task);
            assert_eq!(error.code, "opencode_failed");
        }
        assert_eq!(runtime.recorded().prompts.len(), 1);
        assert!(
            events
                .iter()
                .all(|e| e.payload["signal"] != "agent.modulator")
        );
    }
}
