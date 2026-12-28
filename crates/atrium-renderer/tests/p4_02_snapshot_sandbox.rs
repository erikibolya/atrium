//! P4-02 source snapshot, sandbox plan/capability and real bubblewrap containment tests.
#![allow(clippy::all, clippy::pedantic)]

mod support;

use atrium_contracts::renderer::{
    RenderAction, RenderLimits, RenderNetworkPolicy, RenderProject, RenderRequest,
    RenderVariantRequest, RendererAdapter, RendererSandboxMode, Viewport,
};
use atrium_contracts::validation::Validate as _;
use atrium_core::renderer::RendererErrorKind;
use atrium_renderer::sandbox::{
    SandboxConfig, build_sandbox_launch, probe_sandbox_capabilities, sandbox_config_from_lookup,
};
use atrium_renderer::{RenderWorkspace, SnapshotError, SnapshotOptions, prepare_source_snapshot};
use support::*;

#[tokio::test]
async fn snapshot_excludes_git_env_keys_untracked_ignored_and_is_readonly() {
    let root = unique_temp("snapshot");
    let (repo, commit) = create_fixture_repo(&root);
    let git = find_git();
    let ws_root = root.join("work");
    std::fs::create_dir_all(&ws_root).unwrap();
    let workspace = RenderWorkspace::create(&ws_root).unwrap();
    let options = SnapshotOptions::new(git.clone());
    let snapshot = prepare_source_snapshot(
        &repo,
        &commit,
        workspace.source_dir(),
        workspace.root(),
        &options,
    )
    .await
    .expect("snapshot");
    assert_eq!(snapshot.resolved_commit, commit);
    assert_eq!(snapshot.requested_commit, commit);
    assert!(snapshot.file_count >= 4);
    assert!(snapshot.total_bytes > 0);
    let source = workspace.source_dir();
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
    assert!(!workspace.root().join(".source-archive.tar").exists());
    assert!(
        std::fs::metadata(source.join("index.html"))
            .unwrap()
            .permissions()
            .readonly()
    );
    assert!(
        std::fs::OpenOptions::new()
            .write(true)
            .open(source.join("index.html"))
            .is_err()
    );

    // Ref resolution produces the same commit.
    let branch = git_command(&git, &repo, &["rev-parse", "--abbrev-ref", "HEAD"]);
    let ws2_root = root.join("work2");
    std::fs::create_dir_all(&ws2_root).unwrap();
    let workspace2 = RenderWorkspace::create(&ws2_root).unwrap();
    let from_ref = prepare_source_snapshot(
        &repo,
        &branch,
        workspace2.source_dir(),
        workspace2.root(),
        &options,
    )
    .await
    .expect("snapshot from ref");
    assert_eq!(from_ref.resolved_commit, commit);
    assert_eq!(from_ref.requested_commit, branch);

    // Invalid refs are rejected before git.
    let ws3_root = root.join("work3");
    std::fs::create_dir_all(&ws3_root).unwrap();
    let workspace3 = RenderWorkspace::create(&ws3_root).unwrap();
    for bad in ["--upload-pack=evil", "", "a..b", "with space"] {
        let error = prepare_source_snapshot(
            &repo,
            bad,
            workspace3.source_dir(),
            workspace3.root(),
            &options,
        )
        .await
        .expect_err("invalid ref");
        assert_eq!(error, SnapshotError::InvalidReference, "ref {bad:?}");
        assert_eq!(error.code(), "config_invalid");
    }

    // Byte cap is enforced with a typed infrastructure error.
    let ws4_root = root.join("work4");
    std::fs::create_dir_all(&ws4_root).unwrap();
    let workspace4 = RenderWorkspace::create(&ws4_root).unwrap();
    let mut tiny = SnapshotOptions::new(git);
    tiny.max_bytes = 8;
    let error = prepare_source_snapshot(
        &repo,
        &commit,
        workspace4.source_dir(),
        workspace4.root(),
        &tiny,
    )
    .await
    .expect_err("cap");
    assert_eq!(error, SnapshotError::LimitExceeded);
    assert_eq!(error.code(), "artifact_io_failed");
    assert!(error.is_infrastructure());
    let _ = std::fs::remove_dir_all(&root);
}

#[cfg(unix)]
#[tokio::test]
async fn snapshot_rejects_tracked_symlink_entries() {
    use std::os::unix::fs::symlink;

    let root = unique_temp("snapshot-symlink");
    let git = find_git();
    let repo = root.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::write(repo.join("index.html"), "<html></html>").unwrap();
    std::fs::write(root.join("outside.txt"), "outside secret").unwrap();
    symlink(root.join("outside.txt"), repo.join("link.html")).unwrap();
    git_command(&git, &repo, &["init", "-q"]);
    git_command(&git, &repo, &["add", "-A"]);
    git_command(
        &git,
        &repo,
        &[
            "-c",
            "user.name=Atrium Test",
            "-c",
            "user.email=atrium-test@example.invalid",
            "commit",
            "-q",
            "-m",
            "symlink",
        ],
    );
    let commit = git_command(&git, &repo, &["rev-parse", "HEAD"]);
    let ws_root = root.join("work");
    std::fs::create_dir_all(&ws_root).unwrap();
    let workspace = RenderWorkspace::create(&ws_root).unwrap();
    let error = prepare_source_snapshot(
        &repo,
        &commit,
        workspace.source_dir(),
        workspace.root(),
        &SnapshotOptions::new(git),
    )
    .await
    .expect_err("symlink entry must be rejected");
    assert!(matches!(error, SnapshotError::ArchiveInvalid(_)));
    assert_eq!(error.code(), "artifact_io_failed");
    assert!(!workspace.source_dir().join("link.html").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn sandbox_config_and_process_plan_are_explicitly_dev_only() {
    let config = SandboxConfig {
        mode: RendererSandboxMode::Process,
        ..SandboxConfig::default()
    };
    let capabilities = probe_sandbox_capabilities(&config);
    assert!(capabilities.process.available);
    assert!(capabilities.available_mode_names().contains(&"process"));
    assert!(
        capabilities
            .process
            .reason
            .unwrap_or_default()
            .contains("not a security boundary")
    );
    if !cfg!(unix) {
        assert!(!capabilities.bubblewrap.available);
    }
    if !capabilities.docker.available {
        assert!(capabilities.docker.reason.is_some());
    }

    let root = unique_temp("sandbox-plan");
    let ws_root = root.join("work");
    std::fs::create_dir_all(&ws_root).unwrap();
    let workspace = RenderWorkspace::create(&ws_root).unwrap();
    let adapter = std::env::current_exe().unwrap();
    let request = RenderRequest {
        protocol_version: 1,
        request_id: atrium_contracts::ids::RenderRequestId::parse(REQUEST_ID).unwrap(),
        action: RenderAction::Render,
        adapter: RendererAdapter::StaticHtml,
        adapter_config: serde_json::Map::new(),
        project: RenderProject {
            project_id: atrium_contracts::ids::ProjectId::parse(PROJECT_ID).unwrap(),
            source_dir: ".".to_owned(),
            source_commit: "abc123".to_owned(),
        },
        output_dir: "out".to_owned(),
        variants: vec![RenderVariantRequest {
            id: "desktop".to_owned(),
            name: "Desktop".to_owned(),
            viewport: Viewport {
                width: 1440,
                height: 900,
                device_scale_factor: 1.0,
            },
            route: Some("/".to_owned()),
            theme: None,
        }],
        limits: RenderLimits::default(),
    };
    let launch =
        build_sandbox_launch(&config, &workspace, &request, &adapter, &[]).expect("launch");
    assert!(!launch.security_boundary);
    assert!(launch.dev_only);
    assert!(launch.plan.validate().is_ok());
    assert_eq!(launch.plan.mode, RendererSandboxMode::Process);
    assert!(!launch.plan.security_boundary);
    assert!(launch.plan.dev_only);
    assert_eq!(
        launch
            .env
            .get("DOTNET_ADD_GLOBAL_TOOLS_TO_PATH")
            .map(String::as_str),
        Some("false")
    );
    assert!(!launch.env.contains_key("SSH_AUTH_SOCK"));
    assert!(!launch.env.contains_key("DOCKER_HOST"));
    assert!(!launch.env.contains_key("DATABASE_URL"));
    for key in launch.plan.env_keys.iter() {
        assert!(
            !atrium_core::renderer::is_forbidden_adapter_env_key(key),
            "forbidden key in plan: {key}"
        );
    }

    // A configured security boundary that is unavailable fails typed, never falling back.
    if !probe_sandbox_capabilities(&SandboxConfig {
        mode: RendererSandboxMode::Bubblewrap,
        ..SandboxConfig::default()
    })
    .bubblewrap
    .available
    {
        let bwrap_config = SandboxConfig {
            mode: RendererSandboxMode::Bubblewrap,
            ..SandboxConfig::default()
        };
        let error = build_sandbox_launch(&bwrap_config, &workspace, &request, &adapter, &[])
            .expect_err("unavailable bubblewrap must fail");
        assert_eq!(error.kind, RendererErrorKind::SandboxUnavailable);
    }
    let docker_config = SandboxConfig {
        mode: RendererSandboxMode::Docker,
        docker_image: "example.invalid/none:1".to_owned(),
        docker_bin: std::path::PathBuf::from("atrium-definitely-missing-docker"),
        ..SandboxConfig::default()
    };
    let docker_error = build_sandbox_launch(&docker_config, &workspace, &request, &adapter, &[])
        .expect_err("missing docker must fail");
    assert_eq!(docker_error.kind, RendererErrorKind::SandboxUnavailable);
    let parsed = sandbox_config_from_lookup(
        |key| match key {
            "ATRIUM_RENDERER_NETWORK_POLICY" => Some("isolated_loopback".to_owned()),
            _ => None,
        },
        Vec::new(),
    )
    .unwrap();
    assert_eq!(parsed.network, RenderNetworkPolicy::IsolatedLoopback);
    let _ = std::fs::remove_dir_all(&root);
}

#[cfg(unix)]
#[test]
fn bubblewrap_probe_checks_the_launch_namespaces_and_never_binds_the_host_root() {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    let root = unique_temp("bwrap-probe");
    let config = SandboxConfig {
        mode: RendererSandboxMode::Bubblewrap,
        bwrap_bin: root.join("bwrap"),
        docker_bin: root.join("no-docker"),
        ..SandboxConfig::default()
    };
    // This host allows user and network namespaces but blocks an operation
    // required by the real renderer. Do not return diagnostic output verbatim.
    fs::write(
        &config.bwrap_bin,
        r#"#!/bin/sh
if [ "$1" = "--version" ]; then echo "bubblewrap 0.11.0"; exit 0; fi
printf '%s\n' "$@" > "$0.args"
for arg in "$@"; do
  if [ "$arg" = "--unshare-pid" ] && [ ! -f "$0.allow" ]; then
    echo "denied for PRIVATE_SENTINEL" >&2
    exit 1
  fi
done
exit 0
"#,
    )
    .unwrap();
    fs::set_permissions(&config.bwrap_bin, fs::Permissions::from_mode(0o700)).unwrap();
    let denied = probe_sandbox_capabilities(&config).bubblewrap;
    assert!(
        !denied.available,
        "a partial probe advertised an unusable sandbox"
    );
    assert_eq!(denied.version.as_deref(), Some("0.11.0"));
    assert!(!denied.reason.unwrap().contains("PRIVATE_SENTINEL"));
    let dir = root.join("work");
    fs::create_dir(&dir).unwrap();
    let workspace = RenderWorkspace::create(&dir).unwrap();
    let request = request(
        "abc123",
        RenderAction::Render,
        RendererAdapter::StaticHtml,
        serde_json::Map::new(),
    );
    let adapter = std::env::current_exe().unwrap();
    let err = build_sandbox_launch(&config, &workspace, &request, &adapter, &[]).unwrap_err();
    assert_eq!(err.kind, RendererErrorKind::SandboxUnavailable);
    assert!(!err.message.contains("PRIVATE_SENTINEL"));
    fs::write(root.join("bwrap.allow"), "").unwrap();
    let launch = build_sandbox_launch(&config, &workspace, &request, &adapter, &[]).unwrap();
    assert!(launch.security_boundary && !launch.dev_only);
    let args = fs::read_to_string(root.join("bwrap.args")).unwrap();
    let probe = args.lines().collect::<Vec<_>>();
    for flag in [
        "--unshare-user",
        "--unshare-net",
        "--unshare-pid",
        "--unshare-ipc",
        "--unshare-uts",
        "--die-with-parent",
        "--new-session",
        "--clearenv",
        "--proc",
        "/proc",
        "--dev",
        "/dev",
        "--ro-bind",
        "/usr",
    ] {
        assert!(probe.contains(&flag), "probe is missing {flag}");
        assert!(
            launch.args.iter().any(|arg| arg == flag),
            "launch is missing {flag}"
        );
    }
    assert!(!probe.contains(&"/"));
    assert!(!probe.contains(&"--bind"));
    assert!(!args.contains(&root.to_string_lossy()[..]));
    assert!(!args.contains(&adapter.to_string_lossy()[..]));
    drop(workspace);
    fs::remove_dir_all(root).unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn bubblewrap_real_containment_when_available() {
    use std::path::Path;
    use std::time::Duration;

    use atrium_renderer::RenderInvocation;
    use serde_json::json;

    let capabilities = probe_sandbox_capabilities(&SandboxConfig::default());
    if !capabilities.bubblewrap.available {
        eprintln!(
            "SKIP bubblewrap containment: {}",
            capabilities
                .bubblewrap
                .reason
                .unwrap_or_else(|| "unavailable".to_owned())
        );
        return;
    }
    let root = unique_temp("bwrap");
    let (repo, commit) = create_fixture_repo(&root);
    let git = find_git();
    let fake = find_test_adapter();
    let registry = fake_registry(&fake);
    let render_root = root.join("render-workspaces");
    std::fs::create_dir_all(&render_root).unwrap();
    let mut config = orchestrator_config(&render_root, &git, RendererSandboxMode::Bubblewrap);
    config.sandbox = SandboxConfig {
        mode: RendererSandboxMode::Bubblewrap,
        toolchain_paths: Vec::new(),
        cache_paths: Vec::new(),
        ..SandboxConfig::default()
    };
    let orchestrator = atrium_renderer::Orchestrator::new(registry, config).expect("orchestrator");
    let metadata_for = |entries: &[(&str, serde_json::Value)]| {
        let mut map = atrium_contracts::common::Metadata::new();
        for (key, value) in entries {
            map.insert((*key).to_owned(), value.clone());
        }
        map
    };
    let env_request = request(
        &commit,
        RenderAction::Render,
        RendererAdapter::StaticHtml,
        metadata_for(&[("mode", json!("env_probe"))]),
    );
    let outcome = orchestrator
        .run(RenderInvocation::new(env_request, repo.clone()))
        .await
        .expect("bubblewrap env probe render");
    assert!(outcome.security_boundary);
    assert_eq!(
        outcome.manifest.metadata["sandbox"]["mode"],
        json!("bubblewrap")
    );
    assert_eq!(
        outcome.manifest.metadata["sandbox"]["security_boundary"],
        json!(true)
    );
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
    assert_eq!(map.get("HOME"), Some(&"/work/home"));
    assert_eq!(map.get("DOTNET_ADD_GLOBAL_TOOLS_TO_PATH"), Some(&"false"));
    assert_eq!(map.get("forbidden_present"), Some(&""));

    // Host loopback egress from inside the isolated sandbox network must fail.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("host listener");
    let addr = listener.local_addr().unwrap().to_string();
    let net_request = request(
        &commit,
        RenderAction::Render,
        RendererAdapter::StaticHtml,
        metadata_for(&[("mode", json!("network_probe")), ("target", json!(addr))]),
    );
    let outcome = orchestrator
        .run(RenderInvocation::new(net_request, repo.clone()))
        .await
        .expect("bubblewrap network probe");
    let net_artifact = outcome
        .artifacts
        .iter()
        .find(|artifact| artifact.artifact.path.ends_with("network.txt"))
        .expect("network artifact");
    let report = std::fs::read_to_string(&net_artifact.file_path).unwrap();
    assert!(
        report.contains("reachable=false"),
        "sandbox egress must be blocked: {report}"
    );
    drop(listener);

    // Isolated loopback works inside the sandbox namespace when iproute2 is available.
    let ip_available = ["/usr/sbin/ip", "/sbin/ip", "/bin/ip"]
        .iter()
        .any(|path| Path::new(path).exists());
    if ip_available {
        let mut loopback_config = SandboxConfig {
            mode: RendererSandboxMode::Bubblewrap,
            network: RenderNetworkPolicy::IsolatedLoopback,
            toolchain_paths: Vec::new(),
            cache_paths: Vec::new(),
            ..SandboxConfig::default()
        };
        loopback_config.probe_timeout = Duration::from_secs(5);
        let mut cfg = orchestrator_config(&render_root, &git, RendererSandboxMode::Bubblewrap);
        cfg.sandbox = loopback_config;
        let orchestrator =
            atrium_renderer::Orchestrator::new(fake_registry(&fake), cfg).expect("orchestrator");
        let request =
            request_with_metadata(&commit, metadata_for(&[("mode", json!("loopback_self"))]));
        let outcome = orchestrator
            .run(RenderInvocation::new(request, repo.clone()))
            .await
            .expect("bubblewrap loopback probe");
        let loop_artifact = outcome
            .artifacts
            .iter()
            .find(|artifact| artifact.artifact.path.ends_with("loopback.txt"))
            .expect("loopback artifact");
        let report = std::fs::read_to_string(&loop_artifact.file_path).unwrap();
        assert!(
            report.contains("loopback_self=true"),
            "isolated loopback self-connect must work: {report}"
        );
    } else {
        eprintln!("SKIP isolated loopback self-connect: iproute2 `ip` binary unavailable");
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[cfg(unix)]
fn request_with_metadata(
    commit: &str,
    adapter_config: atrium_contracts::common::Metadata,
) -> RenderRequest {
    request(
        commit,
        RenderAction::Render,
        RendererAdapter::StaticHtml,
        adapter_config,
    )
}
