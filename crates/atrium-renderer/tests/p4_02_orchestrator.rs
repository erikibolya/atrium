//! P4-02 renderer orchestrator/protocol integration tests using a real child-process fake adapter.
#![allow(clippy::all, clippy::pedantic)]

mod support;

use std::time::{Duration, Instant};

use atrium_contracts::renderer::{
    RenderAction, RenderLimits, RendererAdapter, RendererErrorCode, RendererSandboxMode,
};
use atrium_core::renderer::RendererFailureClass;
use atrium_renderer::{OrchestratorError, RenderCancelFlag, RenderInvocation};
use serde_json::json;
use support::*;

fn mode_config(
    mode: &str,
    extra: &[(&str, serde_json::Value)],
) -> atrium_contracts::common::Metadata {
    let mut entries = vec![("mode", json!(mode))];
    entries.extend_from_slice(extra);
    metadata(&entries)
}

fn setup(label: &str) -> (std::path::PathBuf, std::path::PathBuf, String) {
    let root = unique_temp(label);
    let (repo, commit) = create_fixture_repo(&root);
    (root, repo, commit)
}

fn settle(render_root: &std::path::Path) -> usize {
    std::fs::read_dir(render_root)
        .map(|entries| entries.count())
        .unwrap_or(0)
}

#[tokio::test]
async fn orchestrator_sanitizes_manifest_and_collects_artifacts() {
    let (root, repo, commit) = setup("happy");
    let git = find_git();
    let fake = find_test_adapter();
    let orchestrator = orchestrator(
        &root,
        &git,
        fake_registry(&fake),
        RendererSandboxMode::Process,
    );
    let request = support::request(
        &commit,
        RenderAction::Render,
        RendererAdapter::StaticHtml,
        mode_config("sanitize", &[("secret", json!("TEST_RendererSecret_xyz"))]),
    );
    let outcome = orchestrator
        .run(RenderInvocation::new(request, repo))
        .await
        .expect("render succeeds");
    assert_eq!(outcome.manifest.variants.len(), 1);
    assert_eq!(outcome.manifest.artifacts.len(), 1);
    assert_eq!(outcome.artifacts.len(), 1);
    let artifact = &outcome.artifacts[0].artifact;
    assert_eq!(
        artifact.kind,
        atrium_contracts::renderer::RenderArtifactKind::PreviewHtml
    );
    assert_eq!(artifact.path, "variants/desktop/index.html");
    let file_bytes = std::fs::read(&outcome.artifacts[0].file_path).expect("artifact file");
    let html = String::from_utf8(file_bytes.clone()).unwrap();
    assert!(!html.contains("<script"));
    assert!(!html.contains("onerror"));
    assert!(!html.contains("evil.example"));
    assert!(!html.contains("<iframe"));
    assert!(!html.contains("url("));
    assert!(html.contains("color: red"));
    assert!(html.contains("Hello"));
    let expected_hash = atrium_core::renderer::sha256_wire(&file_bytes);
    assert_eq!(artifact.sha256.as_str(), expected_hash);
    assert_eq!(artifact.size_bytes, file_bytes.len() as u64);
    assert!(outcome.manifest.metadata.get("sanitization").is_some());
    let csp = outcome.manifest.metadata["sanitization"]["csp"]["policy"]
        .as_str()
        .unwrap();
    assert_eq!(csp, atrium_contracts::renderer::RENDER_PREVIEW_CSP);
    assert_eq!(
        outcome.manifest.metadata["sandbox"]["mode"],
        json!("process")
    );
    assert_eq!(
        outcome.manifest.metadata["sandbox"]["security_boundary"],
        json!(false)
    );
    assert_eq!(
        outcome.manifest.metadata["sandbox"]["dev_only"],
        json!(true)
    );
    assert!(
        outcome
            .warnings
            .iter()
            .any(|warning| warning.contains("removed <script>"))
    );
    assert!(!outcome.security_boundary);
    assert_eq!(outcome.resolved_commit.len(), 40);

    // Source snapshot excludes secrets/.git/untracked/ignored and is read-only.
    let source = outcome.workspace.source_dir();
    assert!(source.join("index.html").is_file());
    assert!(source.join("styles/site.css").is_file());
    assert!(source.join("assets/logo.svg").is_file());
    assert!(!source.join(".git").exists());
    assert!(!source.join(".env").exists());
    assert!(!source.join("keys/server.pem").exists());
    assert!(!source.join("id_rsa").exists());
    assert!(!source.join("credentials.json").exists());
    assert!(!source.join("untracked.txt").exists());
    assert!(!source.join("ignored.log").exists());
    assert!(
        std::fs::metadata(source.join("index.html"))
            .unwrap()
            .permissions()
            .readonly()
    );

    let render_root = root.join("render-workspaces");
    drop(outcome);
    assert_eq!(settle(&render_root), 0, "workspace must be cleaned on drop");
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn orchestrator_redacts_secrets_and_host_paths_from_logs_stderr_and_warnings() {
    let (root, repo, commit) = setup("redact");
    let git = find_git();
    let fake = find_test_adapter();
    let orchestrator = orchestrator(
        &root,
        &git,
        fake_registry(&fake),
        RendererSandboxMode::Process,
    );
    let secret = "TEST_RendererSecret_abc123";
    let (event_tx, mut event_rx) = tokio::sync::mpsc::unbounded_channel();
    let request = support::request(
        &commit,
        RenderAction::Render,
        RendererAdapter::StaticHtml,
        mode_config("stderr_secret_success", &[("secret", json!(secret))]),
    );
    let outcome = orchestrator
        .run(
            RenderInvocation::new(request, repo.clone())
                .with_known_secrets(vec![secret.to_owned()])
                .with_events(event_tx),
        )
        .await
        .expect("render succeeds");
    assert!(!outcome.stderr_redacted.contains(secret));
    assert!(outcome.stderr_redacted.contains("[REDACTED]"));
    assert!(
        !outcome
            .stderr_redacted
            .contains(&repo.to_string_lossy().to_string())
    );
    let mut events = Vec::new();
    while let Ok(event) = event_rx.try_recv() {
        events.push(event);
    }
    assert!(!events.is_empty());
    for event in &events {
        let debug = format!("{event:?}");
        assert!(!debug.contains(secret), "event leaked secret: {debug}");
    }

    let request = support::request(
        &commit,
        RenderAction::Render,
        RendererAdapter::StaticHtml,
        mode_config("manifest_warning_secret", &[("secret", json!(secret))]),
    );
    let outcome = orchestrator
        .run(
            RenderInvocation::new(request, repo.clone())
                .with_known_secrets(vec![secret.to_owned()]),
        )
        .await
        .expect("render succeeds");
    for warning in &outcome.manifest.warnings {
        assert!(
            !warning.contains(secret),
            "warning leaked secret: {warning}"
        );
        assert!(
            !warning.contains(&root.to_string_lossy().to_string()),
            "warning leaked host path: {warning}"
        );
    }
    assert!(!outcome.manifest.warnings.is_empty());

    let request = support::request(
        &commit,
        RenderAction::Render,
        RendererAdapter::StaticHtml,
        mode_config("error_secret", &[("secret", json!(secret))]),
    );
    let error = orchestrator
        .run(RenderInvocation::new(request, repo).with_known_secrets(vec![secret.to_owned()]))
        .await
        .expect_err("error expected");
    let OrchestratorError::Renderer(error) = error else {
        panic!("expected renderer error");
    };
    assert_eq!(error.code, RendererErrorCode::BuildFailed);
    assert_eq!(
        error.classification,
        atrium_contracts::domain::ProtocolFailureClass::Task
    );
    assert!(!error.message.contains(secret));
    let details = serde_json::Value::Object(error.details).to_string();
    assert!(!details.contains(secret));
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn orchestrator_maps_error_classification_and_manifest_violations() {
    let (root, repo, commit) = setup("errors");
    let git = find_git();
    let fake = find_test_adapter();
    let orchestrator = orchestrator(
        &root,
        &git,
        fake_registry(&fake),
        RendererSandboxMode::Process,
    );
    let cases: &[(&str, RendererErrorCode, RendererFailureClass)] = &[
        (
            "error_task",
            RendererErrorCode::BuildFailed,
            RendererFailureClass::Task,
        ),
        (
            "error_infra",
            RendererErrorCode::Timeout,
            RendererFailureClass::Infrastructure,
        ),
        (
            "error_infra_stale",
            RendererErrorCode::RendererStaleBuild,
            RendererFailureClass::Infrastructure,
        ),
        (
            "error_mismatch",
            RendererErrorCode::ProtocolError,
            RendererFailureClass::Infrastructure,
        ),
        (
            "malformed",
            RendererErrorCode::ProtocolError,
            RendererFailureClass::Infrastructure,
        ),
        (
            "no_terminal",
            RendererErrorCode::ProtocolError,
            RendererFailureClass::Infrastructure,
        ),
        (
            "crash",
            RendererErrorCode::RendererCrash,
            RendererFailureClass::Infrastructure,
        ),
        (
            "binary_junk",
            RendererErrorCode::ProtocolError,
            RendererFailureClass::Infrastructure,
        ),
        (
            "bad_percent",
            RendererErrorCode::ProtocolError,
            RendererFailureClass::Infrastructure,
        ),
        (
            "extra_terminal",
            RendererErrorCode::ProtocolError,
            RendererFailureClass::Infrastructure,
        ),
        (
            "hash_mismatch",
            RendererErrorCode::HashMismatch,
            RendererFailureClass::Infrastructure,
        ),
        (
            "missing_file",
            RendererErrorCode::ArtifactIoFailed,
            RendererFailureClass::Infrastructure,
        ),
        (
            "undeclared",
            RendererErrorCode::ManifestInvalid,
            RendererFailureClass::Infrastructure,
        ),
        (
            "bad_mime",
            RendererErrorCode::ManifestInvalid,
            RendererFailureClass::Infrastructure,
        ),
        (
            "wrong_request_id",
            RendererErrorCode::ManifestInvalid,
            RendererFailureClass::Infrastructure,
        ),
        (
            "wrong_variant_order",
            RendererErrorCode::ManifestInvalid,
            RendererFailureClass::Infrastructure,
        ),
        (
            "wrong_adapter_version",
            RendererErrorCode::RendererStaleBuild,
            RendererFailureClass::Infrastructure,
        ),
    ];
    for (mode, expected_code, expected_class) in cases {
        let request = support::request(
            &commit,
            RenderAction::Render,
            RendererAdapter::StaticHtml,
            mode_config(mode, &[]),
        );
        let error = match orchestrator
            .run(RenderInvocation::new(request, repo.clone()))
            .await
        {
            Ok(_) => panic!("mode {mode} unexpectedly succeeded"),
            Err(OrchestratorError::Cancelled) => panic!("mode {mode} unexpectedly cancelled"),
            Err(OrchestratorError::Renderer(error)) => error,
        };
        assert_eq!(error.code, *expected_code, "mode {mode}");
        let actual_class = match error.classification {
            atrium_contracts::domain::ProtocolFailureClass::Infrastructure => {
                RendererFailureClass::Infrastructure
            }
            atrium_contracts::domain::ProtocolFailureClass::Task => RendererFailureClass::Task,
        };
        assert_eq!(actual_class, *expected_class, "mode {mode}");
    }
    assert_eq!(settle(&root.join("render-workspaces")), 0);
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn orchestrator_validate_action_writes_nothing() {
    let (root, repo, commit) = setup("validate");
    let git = find_git();
    let fake = find_test_adapter();
    let orchestrator = orchestrator(
        &root,
        &git,
        fake_registry(&fake),
        RendererSandboxMode::Process,
    );
    let request = support::request(
        &commit,
        RenderAction::Validate,
        RendererAdapter::StaticHtml,
        mode_config("validate_ok", &[]),
    );
    let outcome = orchestrator
        .run(RenderInvocation::new(request, repo.clone()))
        .await
        .expect("validate succeeds");
    assert!(outcome.artifacts.is_empty());
    assert_eq!(outcome.manifest.variants.len(), 1);
    assert_eq!(
        outcome.manifest.variants[0].preview_path,
        "variants/desktop/index.html"
    );

    let request = support::request(
        &commit,
        RenderAction::Validate,
        RendererAdapter::StaticHtml,
        mode_config("validate_writes", &[]),
    );
    let error = match orchestrator.run(RenderInvocation::new(request, repo)).await {
        Err(OrchestratorError::Renderer(error)) => error,
        other => panic!("unexpected result: {other:?}"),
    };
    assert_eq!(error.code, RendererErrorCode::ProtocolError);
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn orchestrator_enforces_output_and_artifact_caps() {
    let (root, repo, commit) = setup("caps");
    let git = find_git();
    let fake = find_test_adapter();
    let orchestrator = orchestrator(
        &root,
        &git,
        fake_registry(&fake),
        RendererSandboxMode::Process,
    );

    for mode in ["oversize_stdout", "oversize_stderr"] {
        let mut request = request(
            &commit,
            RenderAction::Render,
            RendererAdapter::StaticHtml,
            mode_config(mode, &[]),
        );
        request.limits.max_output_bytes = 4096;
        let error = match orchestrator
            .run(RenderInvocation::new(request, repo.clone()))
            .await
        {
            Err(OrchestratorError::Renderer(error)) => error,
            other => panic!("unexpected result: {other:?}"),
        };
        assert_eq!(error.code, RendererErrorCode::OutputLimit, "mode {mode}");
    }

    let mut too_small_artifact = request(
        &commit,
        RenderAction::Render,
        RendererAdapter::StaticHtml,
        mode_config("success", &[]),
    );
    too_small_artifact.limits.max_artifact_bytes = 10;
    let error = match orchestrator
        .run(RenderInvocation::new(too_small_artifact, repo.clone()))
        .await
    {
        Err(OrchestratorError::Renderer(error)) => error,
        other => panic!("unexpected result: {other:?}"),
    };
    assert_eq!(error.code, RendererErrorCode::ManifestInvalid);

    let mut bad_limits = request(
        &commit,
        RenderAction::Render,
        RendererAdapter::StaticHtml,
        mode_config("success", &[]),
    );
    bad_limits.limits.max_artifacts = 0;
    let error = match orchestrator
        .run(RenderInvocation::new(bad_limits, repo))
        .await
    {
        Err(OrchestratorError::Renderer(error)) => error,
        other => panic!("unexpected result: {other:?}"),
    };
    assert_eq!(error.code, RendererErrorCode::ConfigInvalid);
    assert_eq!(
        error.classification,
        atrium_contracts::domain::ProtocolFailureClass::Task
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn orchestrator_never_repolls_completed_wait_task() {
    let (root, repo, commit) = setup("wait-task");
    let git = find_git();
    let fake = find_test_adapter();
    let orchestrator = orchestrator(
        &root,
        &git,
        fake_registry(&fake),
        RendererSandboxMode::Process,
    );

    for mode in ["oversize_stdout", "oversize_stderr"] {
        for iteration in 0..8 {
            let mut request = request_with_mode(&commit, mode, &[]);
            request.limits.max_output_bytes = 4096;
            let error = match orchestrator
                .run(RenderInvocation::new(request, repo.clone()))
                .await
            {
                Err(OrchestratorError::Renderer(error)) => error,
                other => panic!("mode {mode} iteration {iteration} unexpected result: {other:?}"),
            };
            assert_eq!(
                error.code,
                RendererErrorCode::OutputLimit,
                "mode {mode} iteration {iteration}"
            );
        }
    }

    #[cfg(unix)]
    {
        for mode in ["oversize_stdout_after_exit", "oversize_stderr_after_exit"] {
            let mut request = request_with_mode(&commit, mode, &[]);
            request.limits.max_output_bytes = 4096;
            request.limits.wall_timeout_ms = 5_000;
            let error = match orchestrator
                .run(RenderInvocation::new(request, repo.clone()))
                .await
            {
                Err(OrchestratorError::Renderer(error)) => error,
                other => panic!("mode {mode} unexpected result: {other:?}"),
            };
            assert_eq!(
                error.code,
                RendererErrorCode::OutputLimit,
                "mode {mode}: {error:?}"
            );
        }

        let mut timeout_request = request_with_mode(&commit, "exit_hold", &[]);
        timeout_request.limits.wall_timeout_ms = 250;
        let error = match orchestrator
            .run(RenderInvocation::new(timeout_request, repo.clone()))
            .await
        {
            Err(OrchestratorError::Renderer(error)) => error,
            other => panic!("timeout unexpected result: {other:?}"),
        };
        assert_eq!(error.code, RendererErrorCode::Timeout);

        let mut cancel_request = request_with_mode(&commit, "exit_hold", &[]);
        cancel_request.limits.wall_timeout_ms = 10_000;
        let cancel = RenderCancelFlag::new();
        let cancel_clone = cancel.clone();
        let orchestrator_for_task = orchestrator.clone();
        let repo_for_task = repo.clone();
        let task = tokio::spawn(async move {
            orchestrator_for_task
                .run(RenderInvocation::new(cancel_request, repo_for_task).with_cancel(cancel))
                .await
        });
        tokio::time::sleep(Duration::from_millis(250)).await;
        cancel_clone.cancel();
        let result = task.await.expect("join");
        assert!(matches!(result, Err(OrchestratorError::Cancelled)));
    }

    assert_eq!(settle(&root.join("render-workspaces")), 0);
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn orchestrator_timeout_and_cancellation_kill_process_tree() {
    let (root, repo, commit) = setup("timeout");
    let git = find_git();
    let fake = find_test_adapter();
    let orchestrator = orchestrator(
        &root,
        &git,
        fake_registry(&fake),
        RendererSandboxMode::Process,
    );
    let mut request = request(
        &commit,
        RenderAction::Render,
        RendererAdapter::StaticHtml,
        mode_config("hang", &[]),
    );
    request.limits.wall_timeout_ms = 300;
    let started = Instant::now();
    let error = match orchestrator
        .run(RenderInvocation::new(request, repo.clone()))
        .await
    {
        Err(OrchestratorError::Renderer(error)) => error,
        other => panic!("unexpected result: {other:?}"),
    };
    assert_eq!(error.code, RendererErrorCode::Timeout);
    assert!(started.elapsed() < Duration::from_secs(10));

    let mut cancel_request = request_with_mode(&commit, "hang", &[]);
    cancel_request.limits.wall_timeout_ms = 10_000;
    let cancel = RenderCancelFlag::new();
    let cancel_clone = cancel.clone();
    let orchestrator_for_task = orchestrator.clone();
    let repo_for_task = repo.clone();
    let task = tokio::spawn(async move {
        orchestrator_for_task
            .run(RenderInvocation::new(cancel_request, repo_for_task).with_cancel(cancel))
            .await
    });
    tokio::time::sleep(Duration::from_millis(150)).await;
    let cancelled_at = Instant::now();
    cancel_clone.cancel();
    let result = task.await.expect("join");
    assert!(matches!(result, Err(OrchestratorError::Cancelled)));
    assert!(cancelled_at.elapsed() < Duration::from_secs(5));
    assert_eq!(settle(&root.join("render-workspaces")), 0);

    #[cfg(unix)]
    {
        let marker = format!("atrium-fake-grandchild-{}", std::process::id());
        let mut request = request_with_mode(&commit, "fork", &[("marker", json!(marker.clone()))]);
        request.limits.wall_timeout_ms = 400;
        let error = match orchestrator.run(RenderInvocation::new(request, repo)).await {
            Err(OrchestratorError::Renderer(error)) => error,
            other => panic!("unexpected result: {other:?}"),
        };
        assert_eq!(error.code, RendererErrorCode::Timeout);
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let output = std::process::Command::new("ps")
                .args(["-eo", "args"])
                .output()
                .expect("ps");
            let text = String::from_utf8_lossy(&output.stdout);
            if !text.contains(&marker) || Instant::now() >= deadline {
                assert!(
                    !text.contains(&marker),
                    "grandchild process survived: {marker}"
                );
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
    let _ = std::fs::remove_dir_all(&root);
}

fn request_with_mode(
    commit: &str,
    mode: &str,
    extra: &[(&str, serde_json::Value)],
) -> atrium_contracts::renderer::RenderRequest {
    request(
        commit,
        RenderAction::Render,
        RendererAdapter::StaticHtml,
        mode_config(mode, extra),
    )
}

#[tokio::test]
async fn orchestrator_process_mode_env_probe_and_source_readonly() {
    let (root, repo, commit) = setup("env");
    let git = find_git();
    let fake = find_test_adapter();
    let orchestrator = orchestrator(
        &root,
        &git,
        fake_registry(&fake),
        RendererSandboxMode::Process,
    );
    let request = support::request(
        &commit,
        RenderAction::Render,
        RendererAdapter::StaticHtml,
        mode_config("env_probe", &[]),
    );
    let outcome = orchestrator
        .run(RenderInvocation::new(request, repo.clone()))
        .await
        .expect("env probe render succeeds");
    let env_artifact = outcome
        .artifacts
        .iter()
        .find(|artifact| artifact.artifact.path.ends_with("env.txt"))
        .expect("env artifact");
    let report = std::fs::read_to_string(&env_artifact.file_path).unwrap();
    let map: std::collections::BTreeMap<&str, &str> = report
        .lines()
        .filter_map(|line| line.split_once('='))
        .collect();
    assert_eq!(map.get("DOTNET_ADD_GLOBAL_TOOLS_TO_PATH"), Some(&"false"));
    assert_eq!(map.get("forbidden_present"), Some(&""));
    let home = map.get("HOME").copied().unwrap_or_default();
    assert!(
        home.starts_with(&outcome.workspace.root().to_string_lossy().to_string()),
        "HOME {home} must be inside workspace"
    );
    if std::env::var_os("DATABASE_URL").is_some() {
        assert!(!report.contains("DATABASE_URL="));
    }
    let source_write = std::fs::OpenOptions::new()
        .write(true)
        .open(outcome.workspace.source_dir().join("index.html"));
    assert!(source_write.is_err(), "source snapshot must be read-only");
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn orchestrator_rejects_protocol_adapter_and_output_dir_mismatches() {
    let (root, repo, commit) = setup("selection");
    let git = find_git();
    let fake = find_test_adapter();
    let orchestrator = orchestrator(
        &root,
        &git,
        fake_registry(&fake),
        RendererSandboxMode::Process,
    );

    let mut wrong_protocol = request(
        &commit,
        RenderAction::Render,
        RendererAdapter::StaticHtml,
        mode_config("success", &[]),
    );
    wrong_protocol.protocol_version = 2;
    let error = match orchestrator
        .run(RenderInvocation::new(wrong_protocol, repo.clone()))
        .await
    {
        Err(OrchestratorError::Renderer(error)) => error,
        other => panic!("unexpected result: {other:?}"),
    };
    assert_eq!(error.code, RendererErrorCode::ProtocolError);
    assert_eq!(
        error.details.get("reason"),
        Some(&json!("protocol_unsupported"))
    );

    let unknown_adapter = request(
        &commit,
        RenderAction::Render,
        RendererAdapter::PlaywrightWeb,
        metadata(&[("mode", json!("success"))]),
    );
    let error = match orchestrator
        .run(RenderInvocation::new(unknown_adapter, repo.clone()))
        .await
    {
        Err(OrchestratorError::Renderer(error)) => error,
        other => panic!("unexpected result: {other:?}"),
    };
    assert_eq!(error.code, RendererErrorCode::RendererStaleBuild);

    let stale_constraint = request(
        &commit,
        RenderAction::Render,
        RendererAdapter::StaticHtml,
        mode_config("success", &[]),
    );
    let error = match orchestrator
        .run(
            RenderInvocation::new(stale_constraint, repo.clone())
                .with_adapter_version_constraint("9.9.9"),
        )
        .await
    {
        Err(OrchestratorError::Renderer(error)) => error,
        other => panic!("unexpected result: {other:?}"),
    };
    assert_eq!(error.code, RendererErrorCode::RendererStaleBuild);

    let mut bad_output = request(
        &commit,
        RenderAction::Render,
        RendererAdapter::StaticHtml,
        mode_config("success", &[]),
    );
    bad_output.output_dir = "elsewhere".to_owned();
    let error = match orchestrator
        .run(RenderInvocation::new(bad_output, repo))
        .await
    {
        Err(OrchestratorError::Renderer(error)) => error,
        other => panic!("unexpected result: {other:?}"),
    };
    assert_eq!(error.code, RendererErrorCode::ConfigInvalid);
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn orchestrator_handles_multi_variant_deterministic_ordering() {
    let (root, repo, commit) = setup("variants");
    let git = find_git();
    let fake = find_test_adapter();
    let orchestrator = orchestrator(
        &root,
        &git,
        fake_registry(&fake),
        RendererSandboxMode::Process,
    );
    let mut req = request_with_mode(&commit, "success", &[]);
    req.variants
        .push(atrium_contracts::renderer::RenderVariantRequest {
            id: "phone".to_owned(),
            name: "Phone 390".to_owned(),
            viewport: atrium_contracts::renderer::Viewport {
                width: 390,
                height: 844,
                device_scale_factor: 2.0,
            },
            route: Some("/".to_owned()),
            theme: None,
        });
    req.limits = RenderLimits::default();
    let outcome = orchestrator
        .run(RenderInvocation::new(req, repo))
        .await
        .expect("render");
    assert_eq!(outcome.manifest.variants[0].id, "desktop");
    assert_eq!(outcome.manifest.variants[1].id, "phone");
    assert_eq!(outcome.manifest.artifacts.len(), 2);
}
