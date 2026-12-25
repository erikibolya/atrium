//! Exercise the `run_task` wire payload through both `OpenCode` HTTP sessions.

#[path = "p2_06_worker_support/mod.rs"]
mod support;

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use atrium_contracts::worker::{CommandPayload, CommandResultStatus};
use atrium_worker::executor::AtriumExecutor;
use atrium_worker::opencode::{
    FakeOpenCodeServer, FakeServerConfig, OpenCodeClient, OpenCodeRuntime,
};
use atrium_worker::runtime::Cancellation;
use serde_json::{Value, json};
use support::{
    PROJECT_ID, TestEnv, approve_json, context_for, run_context, run_task_payload,
    verify_ok_command,
};

async fn models_at_prompt(overrides: Value, default: Option<&'static str>) -> Vec<Option<Value>> {
    let mut wire = serde_json::to_value(run_task_payload(Some(&verify_ok_command()))).unwrap();
    wire.as_object_mut().unwrap().remove("model");
    wire.as_object_mut().unwrap().remove("reviewer_model");
    wire.as_object_mut()
        .unwrap()
        .extend(overrides.as_object().unwrap().clone());
    let payload = serde_json::from_value(wire).expect("run_task wire payload");
    // Two independent sessions must also report the provider/model that was selected.
    // Assert the actual requests separately below, including their variant.
    let mut servers = Vec::new();
    for field in ["model", "reviewer_model"] {
        let selection = overrides[field]
            .as_str()
            .or(default)
            .unwrap_or("runtime/default");
        let (provider, id) = selection.split_once('/').unwrap();
        servers.push(
            FakeOpenCodeServer::start(FakeServerConfig {
                summary: approve_json(),
                reported_model_provider: provider.to_owned(),
                reported_model_id: id.split('#').next().unwrap().to_owned(),
                ..FakeServerConfig::default()
            })
            .await
            .unwrap(),
        );
    }
    let urls: Vec<_> = servers.iter().map(|s| s.base_url().to_owned()).collect();
    let next = AtomicUsize::new(0);
    let executor = AtriumExecutor::new(Arc::new(move |config, _| {
        let mut config = config.clone();
        config.process = None;
        config
            .base_url
            .clone_from(&urls[next.fetch_add(1, Ordering::SeqCst)]);
        config.model = default.map(str::to_owned);
        Ok(Arc::new(OpenCodeClient::new(config)?) as Arc<dyn OpenCodeRuntime>)
    }));
    let env = TestEnv::new("session-models");
    env.init_repo(PROJECT_ID);
    let (context, mut receiver) = context_for(
        &env.services(),
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _) = run_context(executor, context, &mut receiver).await;
    assert_eq!(
        execution.status,
        CommandResultStatus::Succeeded,
        "{:?}",
        execution.error
    );

    let mut models = Vec::new();
    let mut selection = None;
    for request in servers.iter().flat_map(FakeOpenCodeServer::requests) {
        if request.path.ends_with("/model") {
            let body: Value = serde_json::from_str(&request.body).unwrap();
            assert!(selection.replace(body["model"].clone()).is_none());
        } else if request.path.ends_with("/prompt") {
            models.push(selection.take());
        }
    }
    assert!(selection.is_none());
    models
}

#[tokio::test]
async fn builder_and_reviewer_override_defaults_and_forward_variants() {
    let models = models_at_prompt(
        json!({"model":"first/builder#fast", "reviewer_model":"second/review#high"}),
        Some("fallback/base"),
    )
    .await;
    assert_eq!(
        models,
        vec![
            Some(json!({"providerID":"first","id":"builder","variant":"fast"})),
            Some(json!({"providerID":"second","id":"review","variant":"high"})),
        ]
    );
}

#[tokio::test]
async fn reviewer_does_not_inherit_builder_override() {
    let models = models_at_prompt(json!({"model":"first/builder"}), Some("fallback/base")).await;
    assert_eq!(
        models,
        vec![
            Some(json!({"providerID":"first","id":"builder"})),
            Some(json!({"providerID":"fallback","id":"base"})),
        ]
    );
}

#[tokio::test]
async fn reviewer_only_override_leaves_builder_to_opencode() {
    let models = models_at_prompt(json!({"reviewer_model":"second/review"}), None).await;
    assert_eq!(
        models,
        vec![None, Some(json!({"providerID":"second","id":"review"}))]
    );
}

#[tokio::test]
async fn legacy_payload_leaves_both_sessions_to_opencode() {
    assert_eq!(models_at_prompt(json!({}), None).await, vec![None, None]);
}
