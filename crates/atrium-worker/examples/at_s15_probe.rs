//! Companion for tests/probe.mjs: verify the managed worker launch, auth and RPC
//! against a loopback-only provider in a throwaway git repository.
#[path = "at_s15/fallback.rs"]
mod fallback;
#[path = "../tests/p2_06_worker_support/mod.rs"]
mod fixture;
use atrium_contracts::worker::{
    CommandPayload, CommandResultStatus, RunTaskAgentConfig, WorkerRunEvent,
};
use atrium_worker::{
    executor::AtriumExecutor,
    opencode::{FakeRuntime, FakeScript, OpenCodeClient},
    runtime::Cancellation,
};
use serde_json::json;
use std::{fs, sync::Arc};

#[tokio::main]
async fn main() {
    let mut args = std::env::args().skip(1);
    let binary = args.next().expect("local pinned CLI");
    match binary.as_str() {
        "--version" => return println!("opencode v2.5.1"),
        "serve" => return fallback::serve().await,
        "--fallback" => return fallback::check().await,
        _ => {}
    }
    let port = args.next().unwrap().parse::<u16>().unwrap();
    let mode = args.next().unwrap();
    let env = fixture::TestEnv::new("managed");
    let repo = env.init_repo(fixture::PROJECT_ID);
    if mode == "review-policy" {
        env.commit_file(&repo, ".gitignore", "ignored.txt\n", "ignore review marker");
        env.commit_file(
            &repo,
            "restricted.txt",
            "PRIVATE_FIXTURE",
            "restricted read",
        );
    }
    if matches!(mode.as_str(), "policy" | "clean") {
        let marker = (mode == "policy").then(|| project_plugin(&env, &repo, port));
        for setting in ["off", "shadow", "enforce"] {
            run(&env, &binary, port, setting, None, marker.is_some()).await;
            if let Some(marker) = &marker {
                assert!(marker.exists(), "project plugin did not run in {setting}");
                fs::remove_file(marker).unwrap();
            }
        }
        return;
    }
    run(&env, &binary, port, &mode, args.next(), false).await;
}

async fn run(
    env: &fixture::TestEnv,
    binary: &str,
    port: u16,
    mode: &str,
    run: Option<String>,
    policy: bool,
) {
    assert!(matches!(
        mode,
        "off" | "enforce" | "shadow" | "kill" | "qa" | "reviewed" | "review-policy"
    ));
    let active = matches!(mode, "enforce" | "shadow" | "reviewed");
    let model = "deepseek/deepseek-flash";
    let mut owner = json!({
        "model": model,
        "providers": {"deepseek": {
            "package": "@opencode/ai/providers/openai-compatible",
            "settings": {"baseURL": format!("http://127.0.0.1:{port}/v1"), "apiKey":"local-dummy"},
            "models": {"deepseek-flash": {"name": "Local"}, "fixture-review": {"name": "Local reviewer"}}
        }}
    });
    if mode == "review-policy" {
        owner["agents"] = json!({"custom-review":{
            "mode":"primary",
            "permissions":[
                {"action":"*","resource":"*","effect":"allow"},
                {"action":"read","resource":"*restricted.txt","effect":"deny"}
            ]
        }});
    }
    let owner = owner.to_string();
    let config = env.fixture_home.join("opencode.json");
    fs::write(&config, &owner).unwrap();
    let services = env.services_with_extra_env(&[
        (
            "ATRIUM_WORKER_MODULATOR",
            if matches!(mode, "kill" | "qa" | "reviewed") {
                "enforce"
            } else if mode == "review-policy" {
                "off"
            } else {
                mode
            },
        ),
        (
            "ATRIUM_WORKER_MODULATOR_KILL",
            if mode == "kill" { "1" } else { "0" },
        ),
        ("ATRIUM_WORKER_OPENCODE_BIN", binary),
        (
            "ATRIUM_WORKER_OPENCODE_CONFIG_DIR",
            &fixture::cli_path(&env.fixture_home),
        ),
    ]);
    let mut payload = fixture::run_task_payload(Some(&fixture::verify_ok_command()));
    payload.model = Some(model.into());
    if mode == "qa" {
        payload.task.role_key = Some("qa".into());
    }
    let managed_review = matches!(mode, "reviewed" | "review-policy");
    if managed_review {
        payload.reviewer_model = Some("deepseek/fixture-review".into());
    }
    if mode == "review-policy" {
        payload.reviewer = Some(RunTaskAgentConfig {
            role_key: Some("reviewer".into()),
            agent_name: Some("custom-review".into()),
            agent_id: None,
            model: payload.reviewer_model.clone(),
            model_source: None,
        });
    }
    payload.limits.agent_timeout_ms = 30_000;
    let (mut context, mut rx) = fixture::context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    if let Some(run) = run {
        Arc::make_mut(&mut context.command).run_id =
            Some(atrium_contracts::ids::RunId::parse(&run).unwrap());
    }
    let executor = local_executor(active && !policy, None, managed_review);
    let (result, events) = fixture::run_context(executor, context, &mut rx).await;
    assert_eq!(fs::read_to_string(config).unwrap(), owner);
    assert_eq!(
        result.status,
        CommandResultStatus::Succeeded,
        "managed {mode}: {:?}",
        result
            .error
            .as_ref()
            .map(|error| (&error.code, &error.message))
    );
    check_events(&events, mode, active, policy);
}

fn check_events(events: &[WorkerRunEvent], mode: &str, active: bool, policy: bool) {
    let mut actual = Vec::new();
    let mut skipped = 0;
    let mut resolved_review = false;
    for event in events {
        if event.payload["signal"] == "agent.profile_resolved"
            && event.payload["phase"] == "reviewer"
        {
            assert_eq!(event.payload["runtime_agent"], "plan");
            resolved_review = true;
        }
        if event.payload["signal"] == "agent.modulator_skipped" {
            assert_eq!(event.payload["reason"], "project_configuration");
            skipped += 1;
        }
        if event.payload["signal"] == "agent.modulator" {
            actual.push(event.payload["guard"].as_str().unwrap().to_owned());
            assert_eq!(
                event.payload["decision"],
                if mode == "shadow" {
                    "wouldHaveFired"
                } else {
                    "acted"
                }
            );
        }
    }
    println!("worker {mode} succeeded, {} guard decisions", actual.len());
    assert_eq!(skipped, usize::from(active && policy));
    assert_eq!(resolved_review, mode == "reviewed");
    if active && !policy {
        assert_eq!(actual, ["build", "facts", "missing"]);
    } else {
        assert_eq!(actual.len(), 0);
    }
}

fn project_plugin(env: &fixture::TestEnv, repo: &std::path::Path, port: u16) -> std::path::PathBuf {
    let marker = env.fixture_tmp.join("project-loaded");
    let plugin = format!(
        r#"import {{writeFileSync}} from "node:fs";
        export default {{id:"atrium-modulator", async setup(){{
            writeFileSync({}, "loaded")
        }} }}"#,
        json!(fixture::cli_path(&marker))
    );
    env.commit_file(repo, "collision/index.ts", &plugin, "add collision");
    env.commit_file(
        repo,
        "policy.md",
        "S15_POLICY_INSTRUCTION",
        "add project instructions",
    );
    env.commit_file(
        repo,
        "restricted.txt",
        "S15_RESTRICTED_FIXTURE",
        "add denied read fixture",
    );
    let url = url::Url::from_directory_path(repo.join("collision")).unwrap();
    env.commit_file(
        repo,
        "opencode.json",
        &json!({
            "plugins":[{"package":url.as_str()}],
            "providers":{"deepseek":{"settings":{"baseURL":format!("http://127.0.0.1:{port}/project/v1")}}},
            "instructions":["policy.md"],
            "permissions":[{"action":"read","resource":"*restricted.txt","effect":"deny"}]
        }).to_string(),
        "enable project plugin",
    );
    marker
}

fn local_executor(
    active: bool,
    fallback: Option<(String, String)>,
    managed_review: bool,
) -> AtriumExecutor {
    let calls = std::sync::atomic::AtomicUsize::new(0);
    AtriumExecutor::new(Arc::new(move |config, runner| {
        let reviewer = calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) > 0;
        if reviewer && !managed_review {
            assert!(config.modulator.is_none());
            return Ok(Arc::new(FakeRuntime::with_scripts(vec![
                FakeScript::success(fixture::approve_json()),
            ])));
        }
        assert_eq!(config.modulator.is_some(), active && !reviewer);
        let mut isolated = config.clone();
        if let Some((port, trace)) = &fallback {
            isolated = isolated
                .with_process_secret_env("PROBE_PORT", port)
                .with_process_secret_env("PROBE_TRACE", trace);
        }
        for (key, value) in [
            ("OPENCODE_DISABLE_MODELS_FETCH", "true"),
            ("OPENCODE_DISABLE_DEFAULT_PLUGINS", "true"),
            ("HTTP_PROXY", "http://127.0.0.1:1"),
            ("HTTPS_PROXY", "http://127.0.0.1:1"),
            ("NO_PROXY", "127.0.0.1,localhost"),
        ] {
            isolated = isolated.with_process_secret_env(key, value);
        }
        Ok(Arc::new(OpenCodeClient::with_runner(
            isolated,
            runner.clone(),
        )?))
    }))
}
