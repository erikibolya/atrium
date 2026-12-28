//! AT-S03 worker runtime coverage: resolved agent/role/worker-default model selection for
//! implementation and independent review, instruction transfer, unavailable-model preflight and
//! actual-model evidence in the run result.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::field_reassign_with_default,
    clippy::assert_is_empty
)]

#[path = "p2_06_worker_support/mod.rs"]
mod support;

use std::collections::HashMap;
use std::sync::Arc;

use atrium_contracts::domain::{
    FailureReason as WireFailureReason, ProtocolFailureClass, TaskKind,
};
use atrium_contracts::worker::{
    CommandPayload, CommandResultPayload, CommandResultStatus, RunTaskAgentConfig,
    RunTaskModelSource, RunTaskResult,
};
use atrium_worker::config::{
    DATA_DIR_ENV, OPENCODE_BIN_ENV, OPENCODE_MODEL_ENV, REPO_ROOT_ENV, RUNTIME_ENV, SERVER_URL_ENV,
    TMP_ROOT_ENV, TOKEN_FILE_ENV, TOOLCHAIN_PATH_ENV, WORKTREE_ROOT_ENV, WorkerConfig,
};
use atrium_worker::exec::CommandRunner;
use atrium_worker::executor::AtriumExecutor;
use atrium_worker::opencode::{
    FakeOpenCodeServer, FakeRuntime, FakeScript, FakeServerConfig, OpenCodeClient, OpenCodeConfig,
    OpenCodeResult, OpenCodeRuntime, ReportedModelShape,
};
use atrium_worker::runtime::{Cancellation, WorkerServices};
use serde_json::json;

use support::*;

fn agent_config(
    role_key: &str,
    agent_id: &str,
    agent_name: &str,
    model: Option<&str>,
    source: RunTaskModelSource,
) -> RunTaskAgentConfig {
    RunTaskAgentConfig {
        role_key: Some(role_key.to_owned()),
        agent_id: Some(agent_id.to_owned()),
        agent_name: Some(agent_name.to_owned()),
        model: model.map(str::to_owned),
        model_source: Some(source),
    }
}

fn services_with_default_model(env: &TestEnv, model: &str) -> Arc<WorkerServices> {
    let env_map = HashMap::from([
        (SERVER_URL_ENV.to_owned(), "http://127.0.0.1:9".to_owned()),
        (
            TOKEN_FILE_ENV.to_owned(),
            env.token_file.to_string_lossy().into_owned(),
        ),
        (
            DATA_DIR_ENV.to_owned(),
            env.data_dir.to_string_lossy().into_owned(),
        ),
        (
            REPO_ROOT_ENV.to_owned(),
            env.repo_root.to_string_lossy().into_owned(),
        ),
        (
            WORKTREE_ROOT_ENV.to_owned(),
            env.worktree_root.to_string_lossy().into_owned(),
        ),
        (
            TMP_ROOT_ENV.to_owned(),
            env.tmp_root.to_string_lossy().into_owned(),
        ),
        (TOOLCHAIN_PATH_ENV.to_owned(), env.toolchain_path_string()),
        (OPENCODE_BIN_ENV.to_owned(), "missing-opencode".to_owned()),
        (RUNTIME_ENV.to_owned(), "opencode".to_owned()),
        (OPENCODE_MODEL_ENV.to_owned(), model.to_owned()),
    ]);
    let config = WorkerConfig::from_lookup(|name| env_map.get(name).cloned())
        .expect("worker config with default model");
    assert_eq!(config.opencode_default_model(), Some(model));
    Arc::new(WorkerServices::build(Arc::new(config)).expect("worker services"))
}

fn expect_run_result(execution: &atrium_worker::runtime::CommandExecutionResult) -> &RunTaskResult {
    assert!(
        execution.result.is_some(),
        "expected result payload; error={:?}",
        execution.error
    );
    match execution.result.as_ref() {
        Some(CommandResultPayload::RunTask(result)) => result,
        other => panic!("expected run_task result, got {other:?}"),
    }
}

fn execution_json(execution: &atrium_worker::runtime::CommandExecutionResult) -> String {
    format!("{execution:?}")
}

#[tokio::test]
async fn implementation_and_reviewer_use_separate_models_agents_and_actual_model_evidence() {
    let env = TestEnv::new("at-s03-models");
    let _repo = env.init_repo(PROJECT_ID);

    let mut agent_script = FakeScript::success("Implemented with implementation runtime.")
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    agent_script.model = Some("ACME/Agent-Implementation".to_owned());
    let mut reviewer_script = FakeScript::success(approve_json());
    reviewer_script.model = Some("ACME/Agent-Reviewer".to_owned());
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let executor = AtriumExecutor::with_runtime(Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>);

    let services = services_with_default_model(&env, "acme/worker-default");
    let mut payload = run_task_payload_with(
        Some(&verify_ok_command()),
        TaskKind::Implementation,
        "Model routing task",
        &reviewer_template_text(),
    );
    payload.agent_prompt = prompt_payload(
        "Role: programmer\nPROGRAMMER_ROLE_MARKER\nAgent: MILO_INSTRUCTIONS_MARKER\nTask policy.",
    );
    payload.reviewer_template.prompt = prompt_payload(
        "Read-only reviewer.\nREVIEWER_ROLE_MARKER\nAgent: VERA_INSTRUCTIONS_MARKER\n{Verdict contract}.",
    );
    payload.implementation = Some(agent_config(
        "programmer",
        "milo-id",
        "programmer",
        Some("acme/agent-implementation"),
        RunTaskModelSource::Agent,
    ));
    payload.reviewer = Some(agent_config(
        "reviewer",
        "vera-id",
        "reviewer",
        Some("acme/agent-reviewer"),
        RunTaskModelSource::Agent,
    ));

    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Succeeded);
    let result = expect_run_result(&execution);

    let recorded = fake.recorded();
    assert_eq!(recorded.sessions.len(), 2);
    assert_eq!(recorded.sessions[0].agent.as_deref(), Some("programmer"));
    assert_eq!(
        recorded.sessions[0].model.as_deref(),
        Some("acme/agent-implementation"),
        "implementation agent model must come from the selected agent configuration"
    );
    assert_eq!(recorded.sessions[1].agent.as_deref(), Some("reviewer"));
    assert_eq!(
        recorded.sessions[1].model.as_deref(),
        Some("acme/agent-reviewer"),
        "reviewer must use the independent reviewer configuration"
    );
    assert_ne!(recorded.sessions[0].model, recorded.sessions[1].model);
    assert!(recorded.prompts[0].contains("PROGRAMMER_ROLE_MARKER"));
    assert!(recorded.prompts[0].contains("MILO_INSTRUCTIONS_MARKER"));
    assert!(recorded.prompts[1].contains("REVIEWER_ROLE_MARKER"));
    assert!(recorded.prompts[1].contains("VERA_INSTRUCTIONS_MARKER"));

    let agent = result.agent.as_ref().expect("agent stats");
    assert_eq!(agent.model.as_deref(), Some("ACME/Agent-Implementation"));
    assert_eq!(
        agent.stats.get("requested_model"),
        Some(&json!("acme/agent-implementation"))
    );
    assert_eq!(agent.stats.get("model_source"), Some(&json!("agent")));
    assert_eq!(agent.stats.get("agent_name"), Some(&json!("programmer")));
    let reviewer = result.reviewer.as_ref().expect("reviewer outcome");
    assert_eq!(reviewer.model.as_deref(), Some("ACME/Agent-Reviewer"));
    assert_eq!(
        reviewer.verdict,
        Some(atrium_contracts::domain::ReviewVerdict::Approve)
    );
    assert_eq!(result.failure, None);
}

#[tokio::test]
async fn role_level_models_are_forwarded_separately_for_implementation_and_review() {
    let env = TestEnv::new("at-s03-role-models");
    let _repo = env.init_repo(PROJECT_ID);
    let mut agent_script = FakeScript::success("Implemented with role model.")
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 11 }\n");
    agent_script.model = Some("ACME/Role-Implementation".to_owned());
    let mut reviewer_script = FakeScript::success(approve_json());
    reviewer_script.model = Some("ACME/Role-Reviewer".to_owned());
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let executor = AtriumExecutor::with_runtime(Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>);
    let services = services_with_default_model(&env, "acme/worker-default");
    let mut payload = run_task_payload_with(
        Some(&verify_ok_command()),
        TaskKind::Implementation,
        "Role model task",
        &reviewer_template_text(),
    );
    payload.implementation = Some(agent_config(
        "programmer",
        "milo-id",
        "programmer",
        Some("acme/role-implementation"),
        RunTaskModelSource::Role,
    ));
    payload.reviewer = Some(agent_config(
        "reviewer",
        "vera-id",
        "reviewer",
        Some("acme/role-reviewer"),
        RunTaskModelSource::Role,
    ));
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Succeeded);
    let recorded = fake.recorded();
    assert_eq!(
        recorded.sessions[0].model.as_deref(),
        Some("acme/role-implementation")
    );
    assert_eq!(
        recorded.sessions[1].model.as_deref(),
        Some("acme/role-reviewer")
    );
    let result = expect_run_result(&execution);
    let agent = result.agent.as_ref().expect("agent stats");
    assert_eq!(agent.stats.get("model_source"), Some(&json!("role")));
    assert_eq!(
        agent.stats.get("requested_model"),
        Some(&json!("acme/role-implementation"))
    );
    assert_eq!(agent.model.as_deref(), Some("ACME/Role-Implementation"));
    let reviewer = result.reviewer.as_ref().expect("reviewer");
    assert_eq!(reviewer.model.as_deref(), Some("ACME/Role-Reviewer"));
}

#[tokio::test]
async fn worker_default_model_is_used_when_agent_and_role_do_not_select_one() {
    let env = TestEnv::new("at-s03-worker-default");
    let _repo = env.init_repo(PROJECT_ID);
    let mut agent_script = FakeScript::success("Implemented with default model.")
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 7 }\n");
    agent_script.model = Some("ACME/Worker-Default".to_owned());
    let mut reviewer_script = FakeScript::success(approve_json());
    reviewer_script.model = Some("ACME/Worker-Default".to_owned());
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let executor = AtriumExecutor::with_runtime(Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>);
    let services = services_with_default_model(&env, "acme/worker-default");

    let mut payload = run_task_payload_with(
        Some(&verify_ok_command()),
        TaskKind::Implementation,
        "Worker default model",
        &reviewer_template_text(),
    );
    payload.implementation = Some(agent_config(
        "programmer",
        "milo-id",
        "programmer",
        None,
        RunTaskModelSource::WorkerDefault,
    ));
    payload.reviewer = Some(agent_config(
        "reviewer",
        "vera-id",
        "reviewer",
        None,
        RunTaskModelSource::WorkerDefault,
    ));
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Succeeded);
    let recorded = fake.recorded();
    assert_eq!(
        recorded.sessions[0].model.as_deref(),
        Some("acme/worker-default")
    );
    assert_eq!(
        recorded.sessions[1].model.as_deref(),
        Some("acme/worker-default")
    );
    let agent = expect_run_result(&execution)
        .agent
        .clone()
        .expect("agent stats");
    assert_eq!(
        agent.stats.get("model_source"),
        Some(&json!("worker_default"))
    );
    assert_eq!(
        agent.model.as_deref(),
        Some("ACME/Worker-Default"),
        "evidence keeps the runtime-reported actual model, not the configured default"
    );
}

#[tokio::test]
async fn unavailable_implementation_model_stops_before_prompting_without_fallback() {
    let env = TestEnv::new("at-s03-unavailable-impl");
    let _repo = env.init_repo(PROJECT_ID);
    let agent_script =
        FakeScript::success("must not run").with_available_models(vec!["allowed/model".to_owned()]);
    let reviewer_script = FakeScript::success(approve_json());
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let executor = AtriumExecutor::with_runtime(Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>);
    let services = env.services();

    let mut payload = run_task_payload_with(
        Some(&verify_ok_command()),
        TaskKind::Implementation,
        "Unavailable implementation model",
        &reviewer_template_text(),
    );
    payload.implementation = Some(agent_config(
        "programmer",
        "milo-id",
        "programmer",
        Some("missing/model"),
        RunTaskModelSource::Agent,
    ));
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let result = expect_run_result(&execution);
    let failure = result.failure.as_ref().expect("failure");
    assert_eq!(failure.reason, WireFailureReason::ConfigurationFailed);
    assert_eq!(failure.classification, ProtocolFailureClass::Infrastructure);
    assert!(failure.message.contains("missing/model"));
    assert!(
        failure.message.contains("no fallback provider/model"),
        "{}",
        failure.message
    );
    assert!(
        failure
            .message
            .to_ascii_lowercase()
            .contains("before prompting")
    );
    let recorded = fake.recorded();
    assert!(recorded.prompts.is_empty(), "no prompt may be sent");
    assert!(
        recorded.sessions.is_empty(),
        "session setup must reject unavailable model"
    );
    assert!(
        result.verify.is_none(),
        "verify must not run after agent preflight failure"
    );
    let json = execution_json(&execution);
    assert!(!json.contains("allowed/model"));
}

#[tokio::test]
async fn unavailable_reviewer_model_is_reported_as_independent_reviewer_failure() {
    let env = TestEnv::new("at-s03-unavailable-review");
    let _repo = env.init_repo(PROJECT_ID);
    let mut agent_script = FakeScript::success("Implemented change.")
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 9 }\n");
    agent_script.model = Some("ACME/Agent-Implementation".to_owned());
    let reviewer_script = FakeScript::success(approve_json())
        .with_available_models(vec!["allowed/reviewer".to_owned()]);
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let executor = AtriumExecutor::with_runtime(Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>);
    let services = env.services();

    let mut payload = run_task_payload_with(
        Some(&verify_ok_command()),
        TaskKind::Implementation,
        "Unavailable reviewer model",
        "Read-only reviewer prompt.",
    );
    payload.implementation = Some(agent_config(
        "programmer",
        "milo-id",
        "programmer",
        Some("acme/agent-implementation"),
        RunTaskModelSource::Agent,
    ));
    payload.reviewer = Some(agent_config(
        "reviewer",
        "vera-id",
        "reviewer",
        Some("missing/reviewer"),
        RunTaskModelSource::Agent,
    ));
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let result = expect_run_result(&execution);
    let failure = result.failure.as_ref().expect("failure");
    assert_eq!(failure.reason, WireFailureReason::ReviewerConfigFailed);
    let reviewer = result.reviewer.as_ref().expect("reviewer outcome");
    let reviewer_failure = reviewer.failure.as_ref().expect("reviewer failure");
    assert_eq!(reviewer_failure.code, "reviewer_config_failed");
    assert!(reviewer_failure.message.contains("missing/reviewer"));
    assert!(
        reviewer_failure
            .message
            .contains("no fallback provider/model")
    );
    assert!(reviewer.verdict.is_none());
    assert!(reviewer.model.is_none(), "no reviewer model ran");
    let recorded = fake.recorded();
    assert_eq!(
        recorded.sessions.len(),
        1,
        "only the implementation session may start"
    );
    assert_eq!(
        recorded.prompts.len(),
        1,
        "reviewer prompt must not be sent"
    );
    assert!(
        result.verify.is_some(),
        "verify runs before the reviewer phase"
    );
}

fn http_executor_for(base_url: String) -> AtriumExecutor {
    AtriumExecutor::new(Arc::new(
        move |config: &OpenCodeConfig,
              _runner: &CommandRunner|
              -> OpenCodeResult<Arc<dyn OpenCodeRuntime>> {
            let mut config = config.clone();
            config.process = None;
            config.base_url.clone_from(&base_url);
            let client = OpenCodeClient::new(config)?;
            Ok(Arc::new(client) as Arc<dyn OpenCodeRuntime>)
        },
    ))
}

async fn run_v2_review(
    config: FakeServerConfig,
) -> (
    FakeOpenCodeServer,
    atrium_worker::runtime::CommandExecutionResult,
) {
    let server = FakeOpenCodeServer::start(FakeServerConfig {
        version: "2.5.1".into(),
        primary_agents: vec!["build".into(), "custom-review".into()],
        summary: approve_json(),
        ..config
    })
    .await
    .unwrap();
    let env = TestEnv::new("v2-review-policy");
    env.init_repo(PROJECT_ID);
    let mut payload = run_task_payload(Some(&verify_ok_command()));
    payload.model = Some("anthropic/claude-test".into());
    payload.reviewer = Some(agent_config(
        "reviewer",
        "vera",
        "custom-review",
        Some("anthropic/claude-test"),
        RunTaskModelSource::Role,
    ));
    let (context, mut receiver) = context_for(
        &env.services(),
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _) = run_context(
        http_executor_for(server.base_url().to_owned()),
        context,
        &mut receiver,
    )
    .await;
    (server, execution)
}

#[test]
fn v2_review_completes_on_a_one_mib_stack() {
    // The Windows executable's main stack is smaller than the test harness.
    std::thread::Builder::new()
        .name("review-http".into())
        .stack_size(1024 * 1024)
        .spawn(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .unwrap()
                .block_on(async {
                    let (server, execution) = run_v2_review(FakeServerConfig::default()).await;
                    assert_eq!(execution.status, CommandResultStatus::Succeeded);
                    assert_eq!(
                        server
                            .requests()
                            .iter()
                            .filter(|r| r.path.ends_with("/prompt"))
                            .count(),
                        2
                    );
                    assert_eq!(
                        expect_run_result(&execution)
                            .reviewer
                            .as_ref()
                            .unwrap()
                            .verdict,
                        Some(atrium_contracts::domain::ReviewVerdict::Approve)
                    );
                });
        })
        .unwrap()
        .join()
        .unwrap();
}

#[tokio::test]
async fn v2_reviewer_restricts_a_mutation_capable_primary_only_for_review() {
    let (server, execution) = run_v2_review(FakeServerConfig::default()).await;
    assert_eq!(
        execution.status,
        CommandResultStatus::Succeeded,
        "{:?}",
        execution.error
    );
    let requests = server.requests();
    let creates: Vec<_> = requests
        .iter()
        .enumerate()
        .filter(|(_, req)| req.method == "POST" && req.path == "/api/session")
        .map(|(i, req)| {
            (
                i,
                serde_json::from_str::<serde_json::Value>(&req.body).unwrap(),
            )
        })
        .collect();
    assert_eq!(creates.len(), 2);
    assert!(creates[0].1.get("permissions").is_none());
    let rules = creates[1].1["permissions"]
        .as_array()
        .expect("review policy");
    assert_eq!(
        rules[0],
        json!({"action":"*","resource":"*","effect":"deny"})
    );
    for action in ["read", "glob", "grep"] {
        assert!(rules.contains(&json!({"action":action,"resource":"*","effect":"allow"})));
    }
    for path in ["*.env", "restricted.txt"] {
        assert!(rules.contains(&json!({"action":"read","resource":path,"effect":"deny"})));
    }
    assert!(rules.iter().all(|rule| rule["effect"] == "deny"
        || matches!(rule["action"].as_str(), Some("read" | "glob" | "grep"))));
    let review = &requests[creates[1].0 + 1..];
    let index = |method: &str, suffix: &str| {
        review
            .iter()
            .position(|r| r.method == method && r.path.ends_with(suffix))
            .unwrap()
    };
    let agent = index("POST", "/agent");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&review[agent].body).unwrap()["agent"],
        "custom-review"
    );
    let verify = index("GET", "/api/session/ses_fake_1");
    assert!(
        agent < verify && index("POST", "/model") < verify && verify < index("POST", "/prompt")
    );
}

async fn assert_review_policy_failure(config: FakeServerConfig, after_selection: bool) {
    let (server, execution) = run_v2_review(config).await;
    let requests = server.requests();
    let review = &requests[requests
        .iter()
        .rposition(|r| r.path == "/api/session")
        .unwrap()..];
    assert!(
        !review.iter().any(|r| r.path.ends_with("/prompt")),
        "unprotected review was prompted"
    );
    assert_eq!(
        review.iter().any(|r| r.path.ends_with("/model")),
        after_selection
    );
    assert_eq!(server.abort_count(), 1);
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let result = expect_run_result(&execution);
    assert_eq!(
        result.failure.as_ref().unwrap().reason,
        WireFailureReason::ReviewerConfigFailed
    );
    assert!(result.reviewer.as_ref().unwrap().verdict.is_none());
    assert!(
        result.agent.as_ref().unwrap().stats["ai_usage"]
            .get("reviewer")
            .is_none()
    );
}

#[tokio::test]
async fn v2_reviewer_stops_if_creation_ignores_permissions() {
    assert_review_policy_failure(
        FakeServerConfig {
            ignore_permissions: true,
            ..Default::default()
        },
        false,
    )
    .await;
}

#[tokio::test]
async fn v2_reviewer_stops_if_selection_drops_permissions() {
    assert_review_policy_failure(
        FakeServerConfig {
            drop_permissions_on_read: true,
            ..Default::default()
        },
        true,
    )
    .await;
}

#[tokio::test]
async fn v2_reviewer_stops_if_selection_appends_a_write_grant() {
    assert_review_policy_failure(
        FakeServerConfig {
            append_edit_on_read: true,
            ..Default::default()
        },
        true,
    )
    .await;
}

#[tokio::test]
async fn v2_uses_available_role_agents_and_stops_before_prompt_for_missing_custom_agents() {
    for (builder, reviewer, registered, expected, failure) in [
        ("programmer", "reviewer", false, vec!["plan"], None),
        (
            "programmer",
            "reviewer",
            true,
            vec!["programmer", "reviewer"],
            None,
        ),
        (
            "custom-build",
            "custom-review",
            true,
            vec!["custom-build", "custom-review"],
            None,
        ),
        (
            "unknown-build",
            "reviewer",
            false,
            vec![],
            Some(WireFailureReason::ConfigurationFailed),
        ),
        (
            "programmer",
            "unknown-review",
            false,
            vec![],
            Some(WireFailureReason::ReviewerConfigFailed),
        ),
    ] {
        let mut config = FakeServerConfig {
            version: "2.5.1".into(),
            summary: approve_json(),
            ..Default::default()
        };
        if registered {
            config
                .primary_agents
                .extend([builder.into(), reviewer.into()]);
        }
        let server = FakeOpenCodeServer::start(config).await.unwrap();
        let env = TestEnv::new("v2-role-lookup");
        env.init_repo(PROJECT_ID);
        let mut payload = run_task_payload(Some(&verify_ok_command()));
        payload.implementation = Some(agent_config(
            "programmer",
            "milo",
            builder,
            Some("anthropic/claude-test"),
            RunTaskModelSource::Role,
        ));
        payload.reviewer = Some(agent_config(
            "reviewer",
            "vera",
            reviewer,
            Some("anthropic/claude-test"),
            RunTaskModelSource::Role,
        ));
        let (context, mut receiver) = context_for(
            &env.services(),
            CommandPayload::RunTask(payload),
            Cancellation::new(),
        );
        let (execution, _) = run_context(
            http_executor_for(server.base_url().to_owned()),
            context,
            &mut receiver,
        )
        .await;
        let result = expect_run_result(&execution);
        assert_eq!(
            result.failure.as_ref().map(|f| f.reason),
            failure,
            "{builder}/{reviewer}: {:?}",
            execution.error
        );
        let requests = server.requests();
        if failure.is_none() {
            let review = requests.iter().rfind(|r| r.path == "/api/session").unwrap();
            let session: serde_json::Value = serde_json::from_str(&review.body).unwrap();
            assert_eq!(
                session["permissions"][0],
                json!({"action":"*","resource":"*","effect":"deny"})
            );
        }
        let agents: Vec<_> = requests
            .iter()
            .filter(|r| r.method == "POST" && r.path.ends_with("/agent"))
            .map(|r| serde_json::from_str::<serde_json::Value>(&r.body).unwrap()["agent"].clone())
            .collect();
        assert_eq!(agents, expected, "{builder}/{reviewer}");
        let prompts = match failure {
            None => 2,
            Some(WireFailureReason::ReviewerConfigFailed) => 1,
            _ => 0,
        };
        assert_eq!(
            requests
                .iter()
                .filter(|r| r.path.ends_with("/prompt"))
                .count(),
            prompts
        );
        assert_eq!(
            requests
                .iter()
                .filter(|r| r.path.ends_with("/model"))
                .count(),
            prompts
        );
        assert!(
            requests
                .iter()
                .any(|r| r.path.starts_with("/api/agent?location%5Bdirectory%5D="))
        );
    }
}

#[tokio::test]
async fn local_fake_http_runtime_rejects_unexpected_provider_substitution_and_retains_runtime_model()
 {
    let mut server_config = FakeServerConfig::default();
    server_config.summary = approve_json();
    server_config.available_models = Some(vec![
        "acme/impl-model".to_owned(),
        "acme/review-model".to_owned(),
    ]);
    // The fake server reports its default anthropic/claude-test model even though acme models
    // were selected; that unexpected provider substitution must be rejected explicitly.
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start fake OpenCode server");
    let executor = http_executor_for(server.base_url().to_owned());
    let env = TestEnv::new("at-s03-http-substitution");
    let _repo = env.init_repo(PROJECT_ID);
    let services = env.services();
    let mut payload = run_task_payload_with(
        Some(&verify_ok_command()),
        TaskKind::Implementation,
        "HTTP runtime provider substitution",
        &reviewer_template_text(),
    );
    payload.implementation = Some(agent_config(
        "programmer",
        "milo-id",
        "programmer",
        Some("acme/impl-model"),
        RunTaskModelSource::Agent,
    ));
    payload.reviewer = Some(agent_config(
        "reviewer",
        "vera-id",
        "reviewer",
        Some("acme/review-model"),
        RunTaskModelSource::Agent,
    ));
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("command error");
    assert_eq!(error.code, "model_provider_substituted");
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    let result = expect_run_result(&execution);
    let failure = result.failure.as_ref().expect("failure");
    assert_eq!(failure.reason, WireFailureReason::ConfigurationFailed);
    assert_eq!(failure.classification, ProtocolFailureClass::Infrastructure);
    assert!(
        failure.message.contains("acme/impl-model"),
        "{}",
        failure.message
    );
    assert!(failure.message.contains("acme"), "{}", failure.message);
    assert!(
        failure.message.contains("anthropic/claude-test"),
        "{}",
        failure.message
    );
    assert!(
        failure.message.contains("provider substitution"),
        "{}",
        failure.message
    );
    assert!(
        failure.message.contains("no fallback provider/model"),
        "{}",
        failure.message
    );
    let agent = result.agent.as_ref().expect("agent stats evidence");
    assert_eq!(
        agent.model.as_deref(),
        Some("anthropic/claude-test"),
        "runtime-reported model must be retained as evidence on explicit rejection"
    );
    assert_eq!(
        agent.stats.get("requested_model"),
        Some(&json!("acme/impl-model"))
    );
    assert_eq!(agent.stats.get("model_source"), Some(&json!("agent")));
    assert!(
        result.reviewer.is_none(),
        "reviewer must not run after rejected implementation provider substitution"
    );
    assert!(
        result.verify.is_none(),
        "verify must not run after rejection"
    );

    let requests = server.requests();
    let model_bodies: Vec<String> = requests
        .iter()
        .filter(|request| request.method == "POST" && request.path.ends_with("/model"))
        .map(|request| request.body.clone())
        .collect();
    assert_eq!(model_bodies.len(), 1);
    assert!(model_bodies[0].contains("\"id\":\"impl-model\""));
    assert!(model_bodies[0].contains("\"providerID\":\"acme\""));
    let prompts = requests
        .iter()
        .filter(|request| request.method == "POST" && request.path.ends_with("/prompt"))
        .count();
    assert_eq!(prompts, 1, "only the implementation prompt may be sent");
}

#[tokio::test]
async fn local_fake_http_runtime_rejects_same_provider_model_identity_substitution() {
    let mut server_config = FakeServerConfig::default();
    server_config.summary = approve_json();
    server_config.available_models = Some(vec![
        "acme/impl-model".to_owned(),
        "acme/review-model".to_owned(),
    ]);
    server_config.reported_model_provider = "acme".to_owned();
    server_config.reported_model_id = "canonical-model".to_owned();
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start fake OpenCode server");
    let executor = http_executor_for(server.base_url().to_owned());
    let env = TestEnv::new("at-s03-http-model-substitution");
    let _repo = env.init_repo(PROJECT_ID);
    let services = env.services();
    let mut payload = run_task_payload_with(
        Some(&verify_ok_command()),
        TaskKind::Implementation,
        "HTTP runtime same provider model substitution",
        &reviewer_template_text(),
    );
    payload.implementation = Some(agent_config(
        "programmer",
        "milo-id",
        "programmer",
        Some("acme/impl-model"),
        RunTaskModelSource::Agent,
    ));
    payload.reviewer = Some(agent_config(
        "reviewer",
        "vera-id",
        "reviewer",
        Some("acme/review-model"),
        RunTaskModelSource::Agent,
    ));
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("command error");
    assert_eq!(error.code, "model_identity_substituted");
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    let result = expect_run_result(&execution);
    let failure = result.failure.as_ref().expect("failure");
    assert_eq!(failure.reason, WireFailureReason::ConfigurationFailed);
    assert_eq!(failure.classification, ProtocolFailureClass::Infrastructure);
    assert!(
        failure.message.contains("acme/impl-model"),
        "{}",
        failure.message
    );
    assert!(
        failure.message.contains("acme/canonical-model"),
        "{}",
        failure.message
    );
    assert!(
        failure.message.contains("model identity substitution"),
        "{}",
        failure.message
    );
    assert!(
        failure.message.contains("no fallback provider/model"),
        "{}",
        failure.message
    );
    let agent = result.agent.as_ref().expect("agent stats evidence");
    assert_eq!(
        agent.model.as_deref(),
        Some("acme/canonical-model"),
        "runtime-reported model must be retained as evidence on explicit rejection"
    );
    assert_eq!(
        agent.stats.get("requested_model"),
        Some(&json!("acme/impl-model"))
    );
    assert_eq!(agent.stats.get("model_source"), Some(&json!("agent")));
    assert!(
        result.reviewer.is_none(),
        "reviewer must not run after model substitution"
    );
    assert!(
        result.verify.is_none(),
        "verify must not run after rejection"
    );

    let requests = server.requests();
    let model_bodies: Vec<String> = requests
        .iter()
        .filter(|request| request.method == "POST" && request.path.ends_with("/model"))
        .map(|request| request.body.clone())
        .collect();
    assert_eq!(model_bodies.len(), 1);
    assert!(model_bodies[0].contains("\"id\":\"impl-model\""));
    assert!(model_bodies[0].contains("\"providerID\":\"acme\""));
    let prompts = requests
        .iter()
        .filter(|request| request.method == "POST" && request.path.ends_with("/prompt"))
        .count();
    assert_eq!(prompts, 1, "only the implementation prompt may be sent");
}

#[tokio::test]
async fn local_fake_http_runtime_normalizes_provider_and_model_identity() {
    let mut server_config = FakeServerConfig::default();
    server_config.summary = approve_json();
    server_config.available_models = Some(vec![
        "acme/impl-model".to_owned(),
        "acme/review-model".to_owned(),
    ]);
    server_config.reported_model_shape = ReportedModelShape::FlatFields;
    server_config.reported_model_provider = " ACME ".to_owned();
    server_config.reported_model_id = " Impl-Model ".to_owned();
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start fake OpenCode server");
    let executor = http_executor_for(server.base_url().to_owned());
    let env = TestEnv::new("at-s03-http-normalized-identity");
    let _repo = env.init_repo(PROJECT_ID);
    let services = env.services();
    let mut payload = run_task_payload_with(
        Some(&verify_ok_command()),
        TaskKind::Implementation,
        "HTTP runtime normalized identity",
        &reviewer_template_text(),
    );
    payload.implementation = Some(agent_config(
        "programmer",
        "milo-id",
        "programmer",
        Some(" acme / impl-model #high "),
        RunTaskModelSource::Agent,
    ));
    payload.reviewer = Some(agent_config(
        "reviewer",
        "vera-id",
        "reviewer",
        Some("ACME/IMPL-MODEL"),
        RunTaskModelSource::Agent,
    ));
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(
        execution.status,
        CommandResultStatus::Succeeded,
        "debug={execution:?}"
    );
    let result = expect_run_result(&execution);
    let agent = result.agent.as_ref().expect("agent stats");
    assert_eq!(
        agent.model.as_deref(),
        Some("ACME/Impl-Model"),
        "runtime-reported identity is normalized to trimmed provider/model"
    );
    assert_eq!(
        agent.stats.get("requested_model"),
        Some(&json!("acme/impl-model#high")),
        "configured identity is canonicalized before runtime selection"
    );
    let reviewer = result.reviewer.as_ref().expect("reviewer");
    assert_eq!(reviewer.model.as_deref(), Some("ACME/Impl-Model"));
    assert_eq!(result.failure, None);

    let requests = server.requests();
    let model_bodies: Vec<String> = requests
        .iter()
        .filter(|request| request.method == "POST" && request.path.ends_with("/model"))
        .map(|request| request.body.clone())
        .collect();
    assert_eq!(model_bodies.len(), 2);
    assert!(model_bodies[0].contains("\"id\":\"impl-model\""));
    assert!(model_bodies[0].contains("\"providerID\":\"acme\""));
    assert!(model_bodies[0].contains("\"variant\":\"high\""));
    let agent_bodies: Vec<String> = requests
        .iter()
        .filter(|request| request.method == "POST" && request.path.ends_with("/agent"))
        .map(|request| request.body.clone())
        .collect();
    assert_eq!(agent_bodies.len(), 2);
    assert!(agent_bodies[0].contains("\"agent\":\"programmer\""));
    assert!(agent_bodies[1].contains("\"agent\":\"reviewer\""));
}

#[tokio::test]
async fn local_fake_http_runtime_fails_closed_when_implementation_omits_model_identity() {
    let mut server_config = FakeServerConfig::default();
    server_config.summary = approve_json();
    server_config.available_models = Some(vec![
        "acme/impl-model".to_owned(),
        "acme/review-model".to_owned(),
    ]);
    server_config.omit_model_from_call = Some(0);
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start fake OpenCode server");
    let executor = http_executor_for(server.base_url().to_owned());
    let env = TestEnv::new("at-s03-http-impl-missing-model");
    let _repo = env.init_repo(PROJECT_ID);
    let services = env.services();
    let mut payload = run_task_payload_with(
        Some(&verify_ok_command()),
        TaskKind::Implementation,
        "Implementation missing model identity",
        &reviewer_template_text(),
    );
    payload.implementation = Some(agent_config(
        "programmer",
        "milo-id",
        "programmer",
        Some("acme/impl-model"),
        RunTaskModelSource::Agent,
    ));
    payload.reviewer = Some(agent_config(
        "reviewer",
        "vera-id",
        "reviewer",
        Some("acme/review-model"),
        RunTaskModelSource::Agent,
    ));
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("command error");
    assert_eq!(error.code, "model_identity_missing");
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    let result = expect_run_result(&execution);
    let failure = result.failure.as_ref().expect("failure");
    assert_eq!(failure.reason, WireFailureReason::ConfigurationFailed);
    assert_eq!(failure.classification, ProtocolFailureClass::Infrastructure);
    assert!(
        failure.message.contains("model identity"),
        "{}",
        failure.message
    );
    assert!(
        failure.message.contains("acme/impl-model"),
        "{}",
        failure.message
    );
    assert!(
        failure.message.contains("failed closed"),
        "{}",
        failure.message
    );
    assert!(
        failure.message.contains("no fallback provider/model"),
        "{}",
        failure.message
    );
    let agent = result.agent.as_ref().expect("agent stats evidence");
    assert_eq!(
        agent.model, None,
        "runtime omitted identity, no model fabricated"
    );
    assert_eq!(
        agent.stats.get("requested_model"),
        Some(&json!("acme/impl-model"))
    );
    assert_eq!(agent.stats.get("failed"), Some(&json!(true)));
    assert!(
        result.reviewer.is_none(),
        "reviewer must not run after fail-closed implementation"
    );
    assert!(
        result.verify.is_none(),
        "verify must not run after fail-closed implementation"
    );

    let requests = server.requests();
    let prompts = requests
        .iter()
        .filter(|request| request.method == "POST" && request.path.ends_with("/prompt"))
        .count();
    assert_eq!(prompts, 1, "only the implementation prompt may be sent");
}

#[tokio::test]
async fn local_fake_http_runtime_fails_closed_when_reviewer_omits_model_identity() {
    let mut server_config = FakeServerConfig::default();
    server_config.summary = approve_json();
    server_config.available_models = Some(vec![
        "acme/impl-model".to_owned(),
        "acme/review-model".to_owned(),
    ]);
    server_config.reported_model_provider = "acme".to_owned();
    server_config.reported_model_id = "impl-model".to_owned();
    server_config.omit_model_from_call = Some(1);
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start fake OpenCode server");
    let executor = http_executor_for(server.base_url().to_owned());
    let env = TestEnv::new("at-s03-http-review-missing-model");
    let _repo = env.init_repo(PROJECT_ID);
    let services = env.services();
    let mut payload = run_task_payload_with(
        Some(&verify_ok_command()),
        TaskKind::Implementation,
        "Reviewer missing model identity",
        &reviewer_template_text(),
    );
    payload.implementation = Some(agent_config(
        "programmer",
        "milo-id",
        "programmer",
        Some("acme/impl-model"),
        RunTaskModelSource::Agent,
    ));
    payload.reviewer = Some(agent_config(
        "reviewer",
        "vera-id",
        "reviewer",
        Some("acme/review-model"),
        RunTaskModelSource::Agent,
    ));
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("command error");
    assert_eq!(error.code, "reviewer_model_identity_missing");
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    let result = expect_run_result(&execution);
    let failure = result.failure.as_ref().expect("failure");
    assert_eq!(failure.reason, WireFailureReason::ReviewerConfigFailed);
    assert_eq!(failure.classification, ProtocolFailureClass::Infrastructure);
    assert!(
        failure.message.contains("model identity"),
        "{}",
        failure.message
    );
    assert!(
        failure.message.contains("failed closed"),
        "{}",
        failure.message
    );
    assert!(
        failure.message.contains("acme/review-model"),
        "{}",
        failure.message
    );
    let agent = result.agent.as_ref().expect("agent stats");
    assert_eq!(agent.model.as_deref(), Some("acme/impl-model"));
    let reviewer = result.reviewer.as_ref().expect("reviewer outcome");
    assert!(reviewer.verdict.is_none());
    assert_eq!(reviewer.model, None);
    let reviewer_failure = reviewer.failure.as_ref().expect("reviewer failure");
    assert_eq!(reviewer_failure.code, "reviewer_model_identity_missing");
    assert!(reviewer_failure.message.contains("model identity"));
    assert!(reviewer_failure.message.contains("failed closed"));
    assert!(
        result.verify.is_some(),
        "verify runs before the reviewer phase"
    );

    let requests = server.requests();
    let prompts = requests
        .iter()
        .filter(|request| request.method == "POST" && request.path.ends_with("/prompt"))
        .count();
    assert_eq!(prompts, 2, "implementation and reviewer prompts were sent");
}

#[tokio::test]
async fn unexpected_reviewer_provider_substitution_is_rejected_with_runtime_model_evidence() {
    let env = TestEnv::new("at-s03-review-substitution");
    let _repo = env.init_repo(PROJECT_ID);
    let mut agent_script = FakeScript::success("Implemented change.")
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 9 }\n");
    agent_script.model = Some("ACME/Agent-Implementation".to_owned());
    let mut reviewer_script = FakeScript::success(approve_json());
    reviewer_script.model = Some("other/actual-reviewer".to_owned());
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let executor = AtriumExecutor::with_runtime(Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>);
    let services = env.services();

    let mut payload = run_task_payload_with(
        Some(&verify_ok_command()),
        TaskKind::Implementation,
        "Reviewer provider substitution",
        &reviewer_template_text(),
    );
    payload.implementation = Some(agent_config(
        "programmer",
        "milo-id",
        "programmer",
        Some("acme/agent-implementation"),
        RunTaskModelSource::Agent,
    ));
    payload.reviewer = Some(agent_config(
        "reviewer",
        "vera-id",
        "reviewer",
        Some("acme/agent-reviewer"),
        RunTaskModelSource::Agent,
    ));
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("command error");
    assert_eq!(error.code, "reviewer_model_provider_substituted");
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    let result = expect_run_result(&execution);
    let failure = result.failure.as_ref().expect("failure");
    assert_eq!(failure.reason, WireFailureReason::ReviewerConfigFailed);
    assert_eq!(failure.classification, ProtocolFailureClass::Infrastructure);
    assert!(failure.message.contains("acme/agent-reviewer"));
    assert!(failure.message.contains("other/actual-reviewer"));
    assert!(failure.message.contains("provider substitution"));
    assert!(failure.message.contains("no fallback provider/model"));
    let agent = result.agent.as_ref().expect("agent stats");
    assert_eq!(agent.model.as_deref(), Some("ACME/Agent-Implementation"));
    let reviewer = result.reviewer.as_ref().expect("reviewer outcome");
    assert_eq!(
        reviewer.model.as_deref(),
        Some("other/actual-reviewer"),
        "runtime-reported reviewer model must be retained as evidence"
    );
    assert!(reviewer.verdict.is_none());
    let reviewer_failure = reviewer.failure.as_ref().expect("reviewer failure");
    assert_eq!(reviewer_failure.code, "reviewer_model_provider_substituted");
    assert!(
        result.verify.is_some(),
        "verify runs before the reviewer phase"
    );
    let recorded = fake.recorded();
    assert_eq!(recorded.sessions.len(), 2);
    assert_eq!(
        recorded.sessions[1].model.as_deref(),
        Some("acme/agent-reviewer")
    );
    assert_eq!(recorded.prompts.len(), 2);
}

#[tokio::test]
async fn local_fake_http_runtime_rejects_unavailable_model_before_prompt_without_fallback() {
    let mut server_config = FakeServerConfig::default();
    server_config.summary = approve_json();
    server_config.available_models = Some(vec!["acme/allowed-model".to_owned()]);
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start fake OpenCode server");
    let executor = http_executor_for(server.base_url().to_owned());
    let env = TestEnv::new("at-s03-http-unavailable");
    let _repo = env.init_repo(PROJECT_ID);
    let services = services_with_default_model(&env, "acme/allowed-model");
    let mut payload = run_task_payload_with(
        Some(&verify_ok_command()),
        TaskKind::Implementation,
        "Unavailable HTTP model",
        &reviewer_template_text(),
    );
    payload.implementation = Some(agent_config(
        "programmer",
        "milo-id",
        "programmer",
        Some("acme/unavailable-model"),
        RunTaskModelSource::Agent,
    ));
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let result = expect_run_result(&execution);
    let failure = result.failure.as_ref().expect("failure");
    assert_eq!(failure.reason, WireFailureReason::ConfigurationFailed);
    assert_eq!(failure.classification, ProtocolFailureClass::Infrastructure);
    assert!(failure.message.contains("acme/unavailable-model"));
    assert!(failure.message.contains("no fallback provider/model"));
    assert!(
        server
            .requests()
            .iter()
            .all(|request| !request.path.ends_with("/prompt")),
        "unavailable model must fail before any prompt reaches OpenCode"
    );
    assert!(result.verify.is_none());
}

#[test]
fn invalid_selected_model_is_rejected_before_any_runtime_call() {
    let env = TestEnv::new("at-s03-invalid-model");
    let _repo = env.init_repo(PROJECT_ID);
    let fake = Arc::new(FakeRuntime::new(FakeScript::success(approve_json())));
    let executor = AtriumExecutor::with_runtime(Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>);
    let services = env.services();
    let mut payload = run_task_payload_with(
        Some(&verify_ok_command()),
        TaskKind::Implementation,
        "Invalid model",
        &reviewer_template_text(),
    );
    payload.implementation = Some(agent_config(
        "programmer",
        "milo-id",
        "programmer",
        Some("missing-provider-slash"),
        RunTaskModelSource::Agent,
    ));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    runtime.block_on(async move {
        let (context, mut receiver) = context_for(
            &services,
            CommandPayload::RunTask(payload),
            Cancellation::new(),
        );
        let (execution, _events) = run_context(executor, context, &mut receiver).await;
        assert_eq!(execution.status, CommandResultStatus::Failed);
        let result = expect_run_result(&execution);
        let failure = result.failure.as_ref().expect("failure");
        assert_eq!(failure.reason, WireFailureReason::ConfigurationFailed);
        assert!(failure.message.contains("missing-provider-slash"));
        assert!(failure.message.contains("no fallback provider/model"));
        assert!(fake.recorded().sessions.is_empty());
        assert!(fake.recorded().prompts.is_empty());
    });
}

#[tokio::test]
async fn opencode_default_model_is_recorded_and_validated_when_runtime_selects_it() {
    let env = TestEnv::new("at-s03-opencode-default");
    let _repo = env.init_repo(PROJECT_ID);
    let mut agent_script = FakeScript::success("Implemented with runtime default model.")
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 17 }\n");
    agent_script.model = Some("ACME/OpenCode-Default".to_owned());
    let mut reviewer_script = FakeScript::success(approve_json());
    reviewer_script.model = Some("ACME/OpenCode-Default-Reviewer".to_owned());
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let executor = AtriumExecutor::with_runtime(Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>);
    let services = env.services();
    assert!(
        services.config().opencode_default_model().is_none(),
        "this test exercises OpenCode's own default model selection"
    );

    let mut payload = run_task_payload_with(
        Some(&verify_ok_command()),
        TaskKind::Implementation,
        "OpenCode default model",
        &reviewer_template_text(),
    );
    payload.implementation = Some(agent_config(
        "programmer",
        "milo-id",
        "programmer",
        None,
        RunTaskModelSource::WorkerDefault,
    ));
    payload.reviewer = Some(agent_config(
        "reviewer",
        "vera-id",
        "reviewer",
        None,
        RunTaskModelSource::WorkerDefault,
    ));
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(
        execution.status,
        CommandResultStatus::Succeeded,
        "debug={execution:?}"
    );
    let recorded = fake.recorded();
    assert_eq!(recorded.sessions.len(), 2);
    assert!(
        recorded
            .sessions
            .iter()
            .all(|session| session.model.is_none()),
        "no explicit model is sent so OpenCode supplies its default"
    );
    let result = expect_run_result(&execution);
    let agent = result.agent.as_ref().expect("agent stats");
    assert_eq!(agent.model.as_deref(), Some("ACME/OpenCode-Default"));
    assert_eq!(agent.stats.get("requested_model"), Some(&json!(null)));
    assert_eq!(
        agent.stats.get("model_source"),
        Some(&json!("worker_default"))
    );
    let reviewer = result.reviewer.as_ref().expect("reviewer outcome");
    assert_eq!(
        reviewer.model.as_deref(),
        Some("ACME/OpenCode-Default-Reviewer")
    );
    assert_eq!(result.failure, None);
}

#[tokio::test]
async fn opencode_default_model_reported_invalid_identity_fails_closed_without_leaking() {
    for (reported_model, forbidden) in [
        (
            "openai/sk-1234567890abcdefghijklmnopqrstuv",
            "sk-1234567890abcdefghijklmnopqrstuv",
        ),
        (
            "https://alice:hunter2@models.example.test/openai",
            "hunter2",
        ),
        ("missing-provider-slash", "missing-provider-slash"),
    ] {
        let env = TestEnv::new("at-s03-default-invalid-reported");
        let _repo = env.init_repo(PROJECT_ID);
        let mut agent_script = FakeScript::success("must not be accepted")
            .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 1 }\n");
        agent_script.model = Some(reported_model.to_owned());
        let reviewer_script = FakeScript::success(approve_json());
        let fake = Arc::new(FakeRuntime::with_scripts(vec![
            agent_script,
            reviewer_script,
        ]));
        let executor = AtriumExecutor::with_runtime(Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>);
        let services = env.services();

        let mut payload = run_task_payload_with(
            Some(&verify_ok_command()),
            TaskKind::Implementation,
            "Invalid OpenCode default reported model",
            &reviewer_template_text(),
        );
        payload.implementation = Some(agent_config(
            "programmer",
            "milo-id",
            "programmer",
            None,
            RunTaskModelSource::WorkerDefault,
        ));
        let (context, mut receiver) = context_for(
            &services,
            CommandPayload::RunTask(payload),
            Cancellation::new(),
        );
        let (execution, _events) = run_context(executor, context, &mut receiver).await;
        assert_eq!(execution.status, CommandResultStatus::Failed);
        let error = execution.error.as_ref().expect("command error");
        assert_eq!(error.code, "model_identity_invalid");
        assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
        let result = expect_run_result(&execution);
        let failure = result.failure.as_ref().expect("failure");
        assert_eq!(failure.reason, WireFailureReason::ConfigurationFailed);
        assert_eq!(failure.classification, ProtocolFailureClass::Infrastructure);
        assert!(
            failure.message.contains("failed validation"),
            "{}",
            failure.message
        );
        assert!(
            failure.message.contains("no fallback provider/model"),
            "{}",
            failure.message
        );
        let agent = result.agent.as_ref().expect("agent stats");
        assert_eq!(
            agent.model, None,
            "invalid runtime-reported identity must not be persisted as evidence"
        );
        assert!(result.reviewer.is_none(), "reviewer must not run");
        assert!(result.verify.is_none(), "verify must not run");
        let json = execution_json(&execution);
        assert!(
            !json.contains(forbidden),
            "invalid model value leaked into diagnostics: {json}"
        );
    }
}

#[tokio::test]
async fn local_fake_http_runtime_validates_and_records_opencode_default_model() {
    let mut server_config = FakeServerConfig::default();
    server_config.summary = approve_json();
    server_config.reported_model_provider = "ACME".to_owned();
    server_config.reported_model_id = "Http-Default-Model".to_owned();
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start fake OpenCode server");
    let executor = http_executor_for(server.base_url().to_owned());
    let env = TestEnv::new("at-s03-http-default-model");
    let _repo = env.init_repo(PROJECT_ID);
    let services = env.services();
    let mut payload = run_task_payload_with(
        Some(&verify_ok_command()),
        TaskKind::Implementation,
        "HTTP runtime OpenCode default model",
        &reviewer_template_text(),
    );
    payload.implementation = Some(agent_config(
        "programmer",
        "milo-id",
        "programmer",
        None,
        RunTaskModelSource::WorkerDefault,
    ));
    payload.reviewer = Some(agent_config(
        "reviewer",
        "vera-id",
        "reviewer",
        None,
        RunTaskModelSource::WorkerDefault,
    ));
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(
        execution.status,
        CommandResultStatus::Succeeded,
        "debug={execution:?}"
    );
    let result = expect_run_result(&execution);
    let agent = result.agent.as_ref().expect("agent stats");
    assert_eq!(
        agent.model.as_deref(),
        Some("ACME/Http-Default-Model"),
        "runtime-reported default model is retained as actual evidence"
    );
    assert_eq!(agent.stats.get("requested_model"), Some(&json!(null)));
    let reviewer = result.reviewer.as_ref().expect("reviewer outcome");
    assert_eq!(reviewer.model.as_deref(), Some("ACME/Http-Default-Model"));
    let requests = server.requests();
    assert!(
        requests
            .iter()
            .all(|request| !request.path.ends_with("/model")),
        "no explicit model selection may be sent when OpenCode supplies its default"
    );
}

#[tokio::test]
async fn credential_bearing_selected_model_is_rejected_without_leaking_into_diagnostics() {
    let env = TestEnv::new("at-s03-credential-model");
    let _repo = env.init_repo(PROJECT_ID);
    let fake = Arc::new(FakeRuntime::new(FakeScript::success(approve_json())));
    let executor = AtriumExecutor::with_runtime(Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>);
    let services = env.services();
    let secret = "TEST_ATS03_CREDENTIAL_1234567890";
    let mut payload = run_task_payload_with(
        Some(&verify_ok_command()),
        TaskKind::Implementation,
        "Credential-bearing model",
        &reviewer_template_text(),
    );
    payload.implementation = Some(agent_config(
        "programmer",
        "milo-id",
        "programmer",
        Some(&format!(
            "https://alice:{secret}@models.example.test/openai/gpt"
        )),
        RunTaskModelSource::Agent,
    ));
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let result = expect_run_result(&execution);
    let failure = result.failure.as_ref().expect("failure");
    assert_eq!(failure.reason, WireFailureReason::ConfigurationFailed);
    assert!(
        failure.message.contains("credentials") || failure.message.contains("secrets"),
        "{}",
        failure.message
    );
    assert!(failure.message.contains("no fallback provider/model"));
    assert!(fake.recorded().sessions.is_empty());
    assert!(fake.recorded().prompts.is_empty());
    let json = execution_json(&execution);
    assert!(
        !json.contains(secret),
        "credential value leaked into diagnostics: {json}"
    );
}

#[tokio::test]
async fn failed_implementation_session_rejects_malformed_and_credential_reported_models() {
    for (reported_model, forbidden) in [
        ("missing-provider-slash", "missing-provider-slash"),
        (
            "openai/sk-1234567890abcdefghijklmnopqrstuv",
            "sk-1234567890abcdefghijklmnopqrstuv",
        ),
        (
            "https://alice:hunter2@models.example.test/openai/gpt",
            "hunter2",
        ),
    ] {
        let env = TestEnv::new("at-s03-failed-impl-invalid-model");
        let _repo = env.init_repo(PROJECT_ID);
        let mut failed = FakeScript::failed("ProviderError", "provider failed before completion");
        failed.model = Some(reported_model.to_owned());
        let fake = Arc::new(FakeRuntime::with_scripts(vec![failed]));
        let executor = AtriumExecutor::with_runtime(Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>);
        let services = env.services();
        let mut payload = run_task_payload_with(
            Some(&verify_ok_command()),
            TaskKind::Implementation,
            "Failed implementation with invalid reported model",
            &reviewer_template_text(),
        );
        payload.implementation = Some(agent_config(
            "programmer",
            "milo-id",
            "programmer",
            Some("acme/impl-model"),
            RunTaskModelSource::Agent,
        ));
        let (context, mut receiver) = context_for(
            &services,
            CommandPayload::RunTask(payload),
            Cancellation::new(),
        );
        let (execution, _events) = run_context(executor, context, &mut receiver).await;
        assert_eq!(execution.status, CommandResultStatus::Failed);
        let result = expect_run_result(&execution);
        assert!(result.failure.is_some(), "failed session stays failed");
        let agent = result.agent.as_ref().expect("agent stats evidence");
        assert_eq!(
            agent.model, None,
            "invalid runtime-reported identity on failed implementation session must be dropped"
        );
        assert_eq!(agent.stats.get("failed"), Some(&json!(true)));
        assert!(result.reviewer.is_none(), "reviewer must not run");
        assert!(result.verify.is_none(), "verify must not run");
        let json = execution_json(&execution);
        assert!(
            !json.contains(forbidden),
            "rejected reported model value leaked into serialized result: {json}"
        );
    }
}

#[tokio::test]
async fn failed_reviewer_session_rejects_malformed_and_credential_reported_models() {
    for (reported_model, forbidden) in [
        ("missing-provider-slash", "missing-provider-slash"),
        (
            "openai/sk-1234567890abcdefghijklmnopqrstuv",
            "sk-1234567890abcdefghijklmnopqrstuv",
        ),
        (
            "https://alice:hunter2@models.example.test/openai/gpt",
            "hunter2",
        ),
    ] {
        let env = TestEnv::new("at-s03-failed-reviewer-invalid-model");
        let _repo = env.init_repo(PROJECT_ID);
        let mut agent_script = FakeScript::success("Implemented change for review.")
            .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 5 }\n");
        agent_script.model = Some("ACME/Agent-Implementation".to_owned());
        let mut reviewer_script =
            FakeScript::failed("ProviderError", "reviewer provider failed before verdict");
        reviewer_script.model = Some(reported_model.to_owned());
        let fake = Arc::new(FakeRuntime::with_scripts(vec![
            agent_script,
            reviewer_script,
        ]));
        let executor = AtriumExecutor::with_runtime(Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>);
        let services = env.services();
        let mut payload = run_task_payload_with(
            Some(&verify_ok_command()),
            TaskKind::Implementation,
            "Failed reviewer with invalid reported model",
            &reviewer_template_text(),
        );
        payload.implementation = Some(agent_config(
            "programmer",
            "milo-id",
            "programmer",
            Some("acme/agent-implementation"),
            RunTaskModelSource::Agent,
        ));
        payload.reviewer = Some(agent_config(
            "reviewer",
            "vera-id",
            "reviewer",
            Some("acme/agent-reviewer"),
            RunTaskModelSource::Agent,
        ));
        let (context, mut receiver) = context_for(
            &services,
            CommandPayload::RunTask(payload),
            Cancellation::new(),
        );
        let (execution, _events) = run_context(executor, context, &mut receiver).await;
        assert_eq!(execution.status, CommandResultStatus::Failed);
        let result = expect_run_result(&execution);
        let failure = result.failure.as_ref().expect("failure");
        assert_eq!(failure.reason, WireFailureReason::ReviewerConfigFailed);
        let agent = result.agent.as_ref().expect("agent stats evidence");
        assert_eq!(agent.model.as_deref(), Some("ACME/Agent-Implementation"));
        let reviewer = result.reviewer.as_ref().expect("reviewer outcome");
        assert!(reviewer.verdict.is_none());
        assert_eq!(
            reviewer.model, None,
            "invalid runtime-reported identity on failed reviewer session must be dropped"
        );
        let reviewer_failure = reviewer.failure.as_ref().expect("reviewer failure");
        assert_eq!(reviewer_failure.code, "reviewer_config_failed");
        assert!(
            result.verify.is_some(),
            "verify ran before the reviewer phase"
        );
        let json = execution_json(&execution);
        assert!(
            !json.contains(forbidden),
            "rejected reported model value leaked into serialized result: {json}"
        );
    }
}
