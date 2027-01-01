//! P4-02 worker `design.render` bridge end-to-end tests (real fake-adapter child processes).
#![allow(clippy::all, clippy::pedantic)]
#![allow(clippy::too_many_lines)]

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use atrium_contracts::common::Metadata;
use atrium_contracts::domain::ProtocolFailureClass;
use atrium_contracts::ids::{CommandId, LeaseId, ProjectId, RenderRequestId, Sha256Hash, WorkerId};
use atrium_contracts::renderer::{
    RenderArtifactKind, RenderLimits, RenderVariantRequest, RendererAdapter, RendererSandboxMode,
    Viewport,
};
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::Validate as _;
use atrium_contracts::worker::{
    AdapterVersionInfo, CommandEnvelope, CommandError, CommandPayload, CommandResultPayload,
    CommandResultStatus, DesignRenderCommandPayload, SandboxMode, WORKER_PROTOCOL_VERSION,
    WorkerRestartPolicy, WorkerRunEvent, WorkerRunEventType, WorkerUpdateCommandPayload,
};
use atrium_core::redaction::RedactionConfig;
use atrium_renderer::OrchestratorConfig;
use atrium_renderer::registry::{AdapterDescriptor, RendererRegistry};
use atrium_renderer::sandbox::SandboxConfig;
use atrium_worker::config::{
    DATA_DIR_ENV, OPENCODE_BIN_ENV, REPO_ROOT_ENV, RUNTIME_ENV, SERVER_URL_ENV, TMP_ROOT_ENV,
    TOKEN_FILE_ENV, TOOLCHAIN_PATH_ENV, WORKER_NAME_ENV, WORKTREE_ROOT_ENV, WorkerConfig,
};
use atrium_worker::renderer::upload::{
    ArtifactUploadError, ArtifactUploadFuture, RenderArtifactUploadRequest, RenderArtifactUploader,
    UnconfiguredRenderArtifactUploader, UploadedRenderArtifact,
};
use atrium_worker::renderer::{RendererDispatchHandler, RendererService};
use atrium_worker::runtime::{
    Cancellation, CommandContext, CommandExecutionResult, CommandHandler, EventSink, HandlerFuture,
    WorkerRuntime, WorkerServices,
};
use serde_json::{Value, json};
use tokio::sync::Notify;

#[test]
fn configured_sandbox_must_launch_before_advertising_manual_render() {
    use atrium_contracts::worker::CommandKind;
    use atrium_renderer::sandbox::{BWRAP_BIN_ENV, DOCKER_BIN_ENV, SANDBOX_MODE_ENV};
    use atrium_worker::renderer::STATIC_HTML_BIN_ENV;

    let fixture = WorkerFixture::new("sandbox-gate");
    for mode in ["bubblewrap", "docker", "process"] {
        let service = RendererService::from_lookup(
            &fixture.config,
            TestUploader::new(UploaderMode::Success),
            |name| match name {
                SANDBOX_MODE_ENV => Some(mode.to_owned()),
                STATIC_HTML_BIN_ENV => Some(find_worker_fake_adapter().display().to_string()),
                BWRAP_BIN_ENV | DOCKER_BIN_ENV => {
                    Some(fixture.root.join("missing").display().to_string())
                }
                _ => None,
            },
        )
        .unwrap();
        assert_eq!(service.orchestrator().registry().registrations().len(), 1);
        let runtime = WorkerRuntime::new(
            fixture.config.clone(),
            Arc::new(RecordingInnerHandler {
                calls: Arc::new(AtomicUsize::new(0)),
            }),
        )
        .unwrap()
        .with_command_kinds(vec![CommandKind::DesignGenerate, CommandKind::DesignRender])
        .with_renderers(service.registrations())
        .with_sandbox_modes(service.sandbox_modes());
        let caps = runtime.capabilities();
        assert!(caps.command_kinds.contains(&CommandKind::DesignGenerate));
        assert_eq!(
            caps.command_kinds.contains(&CommandKind::DesignRender),
            mode == "process",
            "{mode}"
        );
        assert_eq!(caps.renderers.len(), usize::from(mode == "process"));
    }
}

const PROJECT_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00";
const TASK_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03";
const RUN_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e04";
const WORKER_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e0d";
const COMMAND_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10";
const LEASE_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e11";
const TEST_RENDER_REQUEST_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20";
const LEASE_TOKEN: &str = "TEST_P402_lease_token_secret_9f2a";
const WORKER_TOKEN: &str = "atr_agt_TEST_p402_worker_token_0123456789abcdefghij";
static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

fn unique_temp(label: &str) -> PathBuf {
    let seq = NEXT_TEMP.fetch_add(1, Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!(
        "atrium-p402-worker-{label}-{}-{seq}",
        std::process::id()
    ));
    let _ = atrium_renderer::workspace::remove_dir_force(&root);
    fs::create_dir_all(&root).unwrap();
    fs::canonicalize(&root).unwrap()
}

fn find_git() -> PathBuf {
    let names: &[&str] = if cfg!(windows) {
        &["git.exe", "git"]
    } else {
        &["git"]
    };
    let mut fallback = None;
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            for name in names {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    if cfg!(windows) {
                        let lower = candidate.to_string_lossy().to_ascii_lowercase();
                        if lower.contains("\\git\\cmd\\") || lower.contains("\\git\\bin\\") {
                            return fs::canonicalize(&candidate).unwrap_or(candidate);
                        }
                        fallback.get_or_insert(candidate);
                    } else {
                        return fs::canonicalize(&candidate).unwrap_or(candidate);
                    }
                }
            }
        }
    }
    if let Some(candidate) = fallback {
        return fs::canonicalize(&candidate).unwrap_or(candidate);
    }
    for root in [
        "C:\\Program Files\\Git\\mingw64\\bin\\git.exe",
        "C:\\Program Files\\Git\\cmd\\git.exe",
    ] {
        let candidate = PathBuf::from(root);
        if candidate.is_file() {
            return candidate;
        }
    }
    panic!("git executable not found");
}

fn extra_tool_dirs() -> Vec<PathBuf> {
    if cfg!(windows) {
        let root = std::env::var_os("SystemRoot")
            .map_or_else(|| PathBuf::from("C:\\Windows"), PathBuf::from);
        vec![root.join("System32")]
    } else {
        ["/bin", "/usr/bin"]
            .into_iter()
            .map(PathBuf::from)
            .filter(|path| path.is_dir())
            .collect()
    }
}

fn find_worker_fake_adapter() -> PathBuf {
    fn collect(dir: &Path, depth: usize, candidates: &mut Vec<PathBuf>) {
        if depth > 7 {
            return;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if path.is_dir() {
                if name != "incremental" && name != ".fingerprint" {
                    collect(&path, depth + 1, candidates);
                }
            } else if name.starts_with("p4_02_worker_fake_adapter")
                && !name.ends_with(".d")
                && !name.ends_with(".pdb")
                && !name.contains(".rmeta")
                && path.is_file()
                && path
                    .to_string_lossy()
                    .to_ascii_lowercase()
                    .contains("atrium-worker")
            {
                candidates.push(path);
            }
        }
    }
    let current = std::env::current_exe().unwrap();
    let mut profile_dir = current.parent().unwrap();
    while let Some(parent) = profile_dir.parent() {
        if parent.join("deps").is_dir() || parent.join("build").is_dir() {
            profile_dir = parent;
            break;
        }
        profile_dir = parent;
    }
    let mut candidates = Vec::new();
    collect(profile_dir, 0, &mut candidates);
    candidates.sort();
    candidates.into_iter().next().unwrap_or_else(|| {
        panic!(
            "worker fake adapter not built under {}",
            profile_dir.display()
        )
    })
}

fn git_command(git: &Path, cwd: &Path, args: &[&str]) -> String {
    let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let output = Command::new(git)
        .arg("-C")
        .arg(cwd)
        .args(args)
        .env_clear()
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", null)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("HOME", cwd)
        .output()
        .expect("git");
    assert!(
        output.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

struct WorkerFixture {
    root: PathBuf,
    config: WorkerConfig,
    services: Arc<WorkerServices>,
    commit: String,
}

impl WorkerFixture {
    fn new(label: &str) -> Self {
        Self::with_host(label, false)
    }

    fn with_host(label: &str, required: bool) -> Self {
        let root = unique_temp(label);
        let data_dir = root.join("data");
        let repo_root = root.join("repos");
        let worktree_root = root.join("worktrees");
        let tmp_root = root.join("tmp");
        let toolchain_dir = root.join("toolchain");
        for dir in [
            &data_dir,
            &repo_root,
            &worktree_root,
            &tmp_root,
            &toolchain_dir,
        ] {
            fs::create_dir_all(dir).unwrap();
        }
        let token_file = root.join("worker.token");
        fs::write(&token_file, format!("{WORKER_TOKEN}\n")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&token_file, fs::Permissions::from_mode(0o600)).unwrap();
        }
        let git = find_git();
        let git_dir = fs::canonicalize(git.parent().unwrap()).unwrap();
        let mut path_dirs = vec![toolchain_dir.clone(), git_dir.clone()];
        path_dirs.extend(extra_tool_dirs());
        let toolchain_string = std::env::join_paths(path_dirs)
            .unwrap()
            .into_string()
            .unwrap();
        let mut env: HashMap<&str, String> = HashMap::from([
            (SERVER_URL_ENV, "http://127.0.0.1:9".to_owned()),
            (WORKER_NAME_ENV, "atrium-worker-test".to_owned()),
            (TOKEN_FILE_ENV, token_file.to_string_lossy().into_owned()),
            (DATA_DIR_ENV, data_dir.to_string_lossy().into_owned()),
            (REPO_ROOT_ENV, repo_root.to_string_lossy().into_owned()),
            (
                WORKTREE_ROOT_ENV,
                worktree_root.to_string_lossy().into_owned(),
            ),
            (TMP_ROOT_ENV, tmp_root.to_string_lossy().into_owned()),
            (TOOLCHAIN_PATH_ENV, toolchain_string),
            (OPENCODE_BIN_ENV, "missing-opencode".to_owned()),
            (RUNTIME_ENV, "opencode".to_owned()),
        ]);
        if required {
            env.insert(
                "ATRIUM_WORKER_HOST_SPACE_FILE",
                root.join("host-space.json").to_string_lossy().into_owned(),
            );
        }
        let config = WorkerConfig::from_lookup(|name| env.get(name).cloned()).expect("config");
        let services = Arc::new(WorkerServices::build(Arc::new(config.clone())).expect("services"));

        let project_repo = repo_root.join(PROJECT_ID);
        fs::create_dir_all(&project_repo).unwrap();
        fs::write(
            project_repo.join("index.html"),
            "<!doctype html><html><body><h1>Worker fixture</h1></body></html>",
        )
        .unwrap();
        git_command(&git, &project_repo, &["init", "-q"]);
        git_command(&git, &project_repo, &["add", "-A"]);
        git_command(
            &git,
            &project_repo,
            &[
                "-c",
                "user.name=Atrium Test",
                "-c",
                "user.email=atrium-test@example.invalid",
                "commit",
                "-q",
                "-m",
                "worker fixture",
            ],
        );
        let commit = git_command(&git, &project_repo, &["rev-parse", "HEAD"]);
        let config = WorkerConfig::from_lookup(|name| env.get(name).cloned()).expect("config");
        Self {
            root,
            config,
            services,
            commit,
        }
    }

    fn handler(
        &self,
        uploader: Arc<dyn RenderArtifactUploader>,
        inner_calls: Arc<AtomicUsize>,
    ) -> RendererDispatchHandler {
        let git = find_git();
        let workspace_root = self.config.tmp_root().join("render-workspaces");
        fs::create_dir_all(&workspace_root).unwrap();
        let mut config = OrchestratorConfig::new(workspace_root, git);
        config.sandbox = SandboxConfig {
            mode: RendererSandboxMode::Process,
            ..SandboxConfig::default()
        };
        let mut registry = RendererRegistry::new();
        registry
            .register(
                AdapterDescriptor::new(
                    RendererAdapter::StaticHtml,
                    env!("CARGO_PKG_VERSION"),
                    vec![1],
                    vec![
                        atrium_contracts::renderer::RenderAction::Validate,
                        atrium_contracts::renderer::RenderAction::Render,
                    ],
                    find_worker_fake_adapter(),
                    vec!["--adapter".to_owned()],
                )
                .expect("descriptor"),
            )
            .expect("register");
        let service = RendererService::custom(registry, config, uploader, "any").expect("service");
        let inner: Arc<dyn CommandHandler> = Arc::new(RecordingInnerHandler { calls: inner_calls });
        RendererDispatchHandler::new(inner, Arc::new(service))
    }

    fn design_render_envelope(
        &self,
        mode: &str,
        extra_config: &[(&str, Value)],
        limits: RenderLimits,
    ) -> CommandEnvelope {
        let issued_at = Timestamp::now().unwrap();
        let expires_at = Timestamp::from_unix_millis(issued_at.unix_millis() + 120_000).unwrap();
        let mut adapter_config = Metadata::new();
        adapter_config.insert("mode".to_owned(), json!(mode));
        adapter_config.insert("secret".to_owned(), json!(LEASE_TOKEN));
        for (key, value) in extra_config {
            adapter_config.insert((*key).to_owned(), value.clone());
        }
        let payload = DesignRenderCommandPayload {
            request_id: Some(
                RenderRequestId::parse(TEST_RENDER_REQUEST_ID).expect("render request id"),
            ),
            adapter: RendererAdapter::StaticHtml,
            source_commit: Some(self.commit.clone()),
            source_ref: None,
            adapter_config,
            variants: vec![RenderVariantRequest {
                id: "desktop".to_owned(),
                name: "Desktop 1440".to_owned(),
                viewport: Viewport {
                    width: 1440,
                    height: 900,
                    device_scale_factor: 1.0,
                },
                route: Some("/".to_owned()),
                theme: Some("light".to_owned()),
            }],
            limits,
            output_prefix: "out".to_owned(),
        };
        CommandEnvelope {
            protocol_version: WORKER_PROTOCOL_VERSION,
            command_id: CommandId::parse(COMMAND_ID).unwrap(),
            idempotency_key: format!("design.render:{COMMAND_ID}:1"),
            attempt: 1,
            kind: atrium_contracts::worker::CommandKind::DesignRender,
            lease_id: LeaseId::parse(LEASE_ID).unwrap(),
            lease_token: LEASE_TOKEN.to_owned(),
            project_id: ProjectId::parse(PROJECT_ID).unwrap(),
            task_id: None,
            run_id: None,
            issued_at,
            expires_at,
            payload: CommandPayload::DesignRender(payload),
        }
    }
}

impl Drop for WorkerFixture {
    fn drop(&mut self) {
        let _ = atrium_renderer::workspace::remove_dir_force(&self.root);
    }
}

fn context_for(
    fixture: &WorkerFixture,
    envelope: CommandEnvelope,
    cancellation: Cancellation,
) -> (CommandContext, tokio::sync::mpsc::Receiver<WorkerRunEvent>) {
    let redaction = RedactionConfig::default()
        .with_known_secret(LEASE_TOKEN.to_owned())
        .with_known_secret(WORKER_TOKEN.to_owned());
    let (events, rx) = EventSink::channel(redaction);
    let context = CommandContext {
        command: Arc::new(envelope),
        worker_id: WorkerId::parse(WORKER_ID).unwrap(),
        lease_expires_at: Timestamp::now().unwrap(),
        events,
        cancellation,
        services: Arc::clone(&fixture.services),
        phase_budget_gate: None,
    };
    (context, rx)
}

struct RecordingInnerHandler {
    calls: Arc<AtomicUsize>,
}

impl CommandHandler for RecordingInnerHandler {
    fn handle(&self, _context: CommandContext) -> HandlerFuture<'_> {
        Box::pin(async move {
            self.calls.fetch_add(1, Ordering::SeqCst);
            CommandExecutionResult::failed(CommandError::new(
                "inner_called",
                ProtocolFailureClass::Infrastructure,
                false,
                "inner handler called",
            ))
        })
    }
}

#[derive(Debug, Clone)]
struct RecordedUpload {
    upload_path: String,
    artifact_path: String,
    kind: RenderArtifactKind,
    mime: String,
    sha256: String,
    size_bytes: u64,
    lease_token: String,
    project_id: ProjectId,
    command_id: CommandId,
    lease_id: LeaseId,
    output_prefix: String,
    content: Vec<u8>,
}

#[derive(Debug, Clone, Copy)]
enum UploaderMode {
    Success,
    Mismatch(fn(&mut atrium_contracts::worker::WorkerArtifactRef)),
    Fail,
    Hang,
}

struct TestUploader {
    mode: UploaderMode,
    uploads: Mutex<Vec<RecordedUpload>>,
    attempts: AtomicUsize,
    started: Notify,
}

impl TestUploader {
    fn new(mode: UploaderMode) -> Arc<Self> {
        Arc::new(Self {
            mode,
            uploads: Mutex::new(Vec::new()),
            attempts: AtomicUsize::new(0),
            started: Notify::new(),
        })
    }

    fn uploads(&self) -> Vec<RecordedUpload> {
        self.uploads.lock().unwrap().clone()
    }
}

impl RenderArtifactUploader for TestUploader {
    fn upload_artifact<'a>(
        &'a self,
        request: RenderArtifactUploadRequest,
    ) -> ArtifactUploadFuture<'a> {
        Box::pin(async move {
            self.attempts.fetch_add(1, Ordering::SeqCst);
            if matches!(self.mode, UploaderMode::Hang) {
                self.started.notify_one();
                std::future::pending::<()>().await;
            }
            if matches!(self.mode, UploaderMode::Fail) {
                return Err(ArtifactUploadError::new("Simulated upload failure.", true));
            }
            let content = tokio::fs::read(&request.file_path)
                .await
                .map_err(|_| ArtifactUploadError::new("Artifact file unreadable.", false))?;
            let expected = Sha256Hash::parse(&request.sha256)
                .map_err(|_| ArtifactUploadError::new("Invalid artifact hash.", false))?;
            atrium_core::renderer::verify_artifact_bytes(
                &content,
                &atrium_core::renderer::ArtifactDigestExpectation {
                    sha256: expected.as_str(),
                    size_bytes: request.size_bytes,
                },
            )
            .map_err(|_| ArtifactUploadError::new("Artifact hash mismatch.", false))?;
            self.uploads.lock().unwrap().push(RecordedUpload {
                upload_path: request.upload_path.clone(),
                artifact_path: request.artifact_path.clone(),
                kind: request.kind,
                mime: request.mime.clone(),
                sha256: request.sha256.clone(),
                size_bytes: request.size_bytes,
                lease_token: request.lease_token.clone(),
                project_id: request.project_id,
                command_id: request.command_id,
                lease_id: request.lease_id,
                output_prefix: request.output_prefix.clone(),
                content,
            });
            let kind = match request.kind {
                RenderArtifactKind::Screenshot => "screenshot",
                RenderArtifactKind::PreviewHtml => "preview_html",
                RenderArtifactKind::Pdf => "pdf",
                RenderArtifactKind::Css => "css",
                RenderArtifactKind::Asset => "asset",
                RenderArtifactKind::Log => "log",
                RenderArtifactKind::Metadata => "metadata",
            };
            let mut receipt = UploadedRenderArtifact {
                artifact_id: None,
                artifact: atrium_contracts::worker::WorkerArtifactRef {
                    kind: kind.to_owned(),
                    path: request.upload_path,
                    sha256: expected,
                    size_bytes: request.size_bytes,
                    mime: request.mime,
                },
            };
            if let UploaderMode::Mismatch(change) = self.mode {
                change(&mut receipt.artifact);
            }
            Ok(receipt)
        })
    }
}

fn drain_events(rx: &mut tokio::sync::mpsc::Receiver<WorkerRunEvent>) -> Vec<WorkerRunEvent> {
    let mut events = Vec::new();
    while let Ok(event) = rx.try_recv() {
        events.push(event);
    }
    events
}

#[tokio::test]
async fn worker_design_render_succeeds_uploads_and_returns_contract_result() {
    check_render_paths("out").await;
}

#[tokio::test]
async fn worker_design_render_default_prefix_stays_on_upload_only() {
    check_render_paths(&format!("design/{PROJECT_ID}/{COMMAND_ID}")).await;
}

async fn check_render_paths(prefix: &str) {
    let fixture = WorkerFixture::new("success");
    let uploader = TestUploader::new(UploaderMode::Success);
    let inner_calls = Arc::new(AtomicUsize::new(0));
    let handler = fixture.handler(uploader.clone(), Arc::clone(&inner_calls));
    let mut envelope = fixture.design_render_envelope("success", &[], RenderLimits::default());
    let CommandPayload::DesignRender(command) = &mut envelope.payload else {
        unreachable!()
    };
    prefix.clone_into(&mut command.output_prefix);
    assert!(envelope.validate().is_ok());
    let (context, mut rx) = context_for(&fixture, envelope, Cancellation::new());
    let result = handler.handle(context).await;
    assert_eq!(inner_calls.load(Ordering::SeqCst), 0);
    assert_eq!(result.status, CommandResultStatus::Succeeded);
    let Some(CommandResultPayload::DesignRender(payload)) = result.result else {
        panic!("expected design render result, got {:?}", result.result);
    };
    assert_eq!(
        payload.manifest.request_id,
        RenderRequestId::parse(TEST_RENDER_REQUEST_ID).expect("render request id")
    );
    assert_eq!(payload.manifest.variants.len(), 1);
    assert_eq!(payload.manifest.variants[0].id, "desktop");
    assert!(payload.manifest.variants[0].screenshot_path.is_none());
    assert_eq!(payload.manifest.artifacts.len(), 1);
    assert_eq!(
        payload.manifest.artifacts[0].path,
        "variants/desktop/index.html"
    );
    assert_eq!(payload.artifacts.len(), 1);
    assert_eq!(result.artifacts.len(), 1);
    assert_eq!(
        payload.artifacts[0].path,
        payload.manifest.artifacts[0].path
    );
    assert_eq!(result.artifacts, payload.artifacts);
    assert_eq!(
        payload.artifacts[0].size_bytes,
        payload.manifest.artifacts[0].size_bytes
    );
    assert_eq!(
        payload.artifacts[0].mime,
        payload.manifest.artifacts[0].mime
    );
    assert_eq!(
        payload.artifacts[0].sha256,
        payload.manifest.artifacts[0].sha256
    );
    assert_eq!(payload.artifacts[0].kind, "preview_html");
    assert_eq!(payload.adapter_versions.len(), 1);
    assert_eq!(
        payload.adapter_versions[0],
        AdapterVersionInfo {
            name: RendererAdapter::StaticHtml,
            adapter_version: env!("CARGO_PKG_VERSION").to_owned(),
            protocol_version: 1,
        }
    );
    assert!(
        payload
            .warnings
            .iter()
            .any(|warning| warning.contains("removed <script>"))
    );
    assert_eq!(
        payload.manifest.metadata["sandbox"]["mode"],
        json!("process")
    );
    assert_eq!(
        payload.manifest.metadata["sandbox"]["security_boundary"],
        json!(false)
    );

    let uploads = uploader.uploads();
    assert_eq!(uploads.len(), 1);
    let upload = &uploads[0];
    assert_eq!(
        upload.upload_path,
        format!("{prefix}/variants/desktop/index.html")
    );
    assert_eq!(upload.artifact_path, "variants/desktop/index.html");
    assert_eq!(upload.kind, RenderArtifactKind::PreviewHtml);
    assert_eq!(upload.mime, "text/html");
    assert_eq!(upload.lease_token, LEASE_TOKEN);
    assert_eq!(upload.project_id, ProjectId::parse(PROJECT_ID).unwrap());
    assert_eq!(upload.command_id, CommandId::parse(COMMAND_ID).unwrap());
    assert_eq!(upload.lease_id, LeaseId::parse(LEASE_ID).unwrap());
    assert_eq!(upload.output_prefix, prefix);
    let html = String::from_utf8(upload.content.clone()).unwrap();
    assert!(!html.contains("<script"));
    assert!(!html.contains(LEASE_TOKEN));
    assert!(html.contains("Desktop 1440"));
    assert_eq!(
        upload.sha256,
        atrium_core::renderer::sha256_wire(&upload.content)
    );
    assert_eq!(upload.size_bytes, upload.content.len() as u64);
    assert_eq!(payload.artifacts[0].sha256.as_str(), upload.sha256);

    // Events are bounded/redacted and include declared artifact metadata (no secrets/host paths).
    let events = drain_events(&mut rx);
    assert!(
        events
            .iter()
            .any(|event| event.event_type == WorkerRunEventType::RunPhaseChanged)
    );
    assert!(
        events
            .iter()
            .any(|event| event.event_type == WorkerRunEventType::RunProgress)
    );
    assert!(
        events
            .iter()
            .any(|event| event.event_type == WorkerRunEventType::RunArtifactDeclared)
    );
    let declared = events
        .iter()
        .find(|event| event.event_type == WorkerRunEventType::RunArtifactDeclared)
        .unwrap();
    assert_eq!(declared.payload["path"], json!(payload.artifacts[0].path));
    assert_eq!(declared.payload["kind"], json!("preview_html"));
    for event in &events {
        let serialized = serde_json::to_string(&event.payload).unwrap();
        assert!(
            !serialized.contains(LEASE_TOKEN),
            "event leaked lease token: {serialized}"
        );
        assert!(
            !serialized.contains(WORKER_TOKEN),
            "event leaked worker token: {serialized}"
        );
        assert!(
            !serialized.contains(&fixture.root.to_string_lossy().to_string()),
            "event leaked host path: {serialized}"
        );
    }
    assert_eq!(
        fixture
            .config
            .tmp_root()
            .join("render-workspaces")
            .read_dir()
            .map_or(0, |entries| entries.count()),
        0,
        "render workspaces must be cleaned after uploads"
    );
}

#[tokio::test]
async fn disk_guard_blocks_render_before_the_adapter_runs_or_uploads() {
    let fixture = WorkerFixture::with_host("disk", true);
    let uploader = TestUploader::new(UploaderMode::Success);
    let handler = fixture.handler(uploader.clone(), Arc::new(AtomicUsize::new(0)));
    let envelope = fixture.design_render_envelope("success", &[], RenderLimits::default());
    let (context, mut rx) = context_for(&fixture, envelope, Cancellation::new());
    let result = handler.handle(context).await;
    assert_eq!(result.status, CommandResultStatus::Failed);
    let error = result.error.unwrap();
    assert_eq!(error.code, "artifact_io_failed");
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    assert!(error.message.contains("disk space"));
    assert_eq!(uploader.attempts.load(Ordering::SeqCst), 0);
    assert!(
        drain_events(&mut rx)
            .iter()
            .all(|e| !e.payload.to_string().contains("render started"))
    );
}

#[tokio::test]
async fn worker_design_render_maps_task_and_infrastructure_errors_without_uploads() {
    let fixture = WorkerFixture::new("errors");
    let uploader = TestUploader::new(UploaderMode::Success);
    let inner_calls = Arc::new(AtomicUsize::new(0));
    let handler = fixture.handler(uploader.clone(), Arc::clone(&inner_calls));
    let cases = [
        ("error_task", "build_failed", ProtocolFailureClass::Task),
        (
            "error_infra",
            "timeout",
            ProtocolFailureClass::Infrastructure,
        ),
        (
            "error_mismatch",
            "protocol_error",
            ProtocolFailureClass::Infrastructure,
        ),
        ("error_secret", "build_failed", ProtocolFailureClass::Task),
        (
            "crash",
            "renderer_crash",
            ProtocolFailureClass::Infrastructure,
        ),
    ];
    for (mode, code, class) in cases {
        let envelope = fixture.design_render_envelope(mode, &[], RenderLimits::default());
        let (context, mut rx) = context_for(&fixture, envelope, Cancellation::new());
        let result = handler.handle(context).await;
        assert_eq!(result.status, CommandResultStatus::Failed, "mode {mode}");
        assert!(result.result.is_none());
        let error = result.error.expect("command error");
        assert_eq!(error.code, code, "mode {mode}");
        assert_eq!(error.classification, class, "mode {mode}");
        assert!(
            !error.message.contains(LEASE_TOKEN),
            "mode {mode} leaked secret"
        );
        assert!(
            !error
                .message
                .contains(&fixture.root.to_string_lossy().to_string()),
            "mode {mode} leaked host path"
        );
        let events = drain_events(&mut rx);
        for event in events {
            let serialized = serde_json::to_string(&event.payload).unwrap();
            assert!(
                !serialized.contains(LEASE_TOKEN),
                "event leaked secret: {serialized}"
            );
        }
    }
    assert!(uploader.uploads().is_empty());
    assert_eq!(uploader.attempts.load(Ordering::SeqCst), 0);

    // Invalid payload validation -> task config_invalid, no process/uploads.
    let issued_at = Timestamp::now().unwrap();
    let invalid_payload = DesignRenderCommandPayload {
        request_id: None,
        adapter: RendererAdapter::StaticHtml,
        source_commit: Some(fixture.commit.clone()),
        source_ref: None,
        adapter_config: Metadata::new(),
        variants: Vec::new(),
        limits: RenderLimits::default(),
        output_prefix: "out".to_owned(),
    };
    let envelope = CommandEnvelope {
        protocol_version: WORKER_PROTOCOL_VERSION,
        command_id: CommandId::parse(COMMAND_ID).unwrap(),
        idempotency_key: "invalid".to_owned(),
        attempt: 1,
        kind: atrium_contracts::worker::CommandKind::DesignRender,
        lease_id: LeaseId::parse(LEASE_ID).unwrap(),
        lease_token: LEASE_TOKEN.to_owned(),
        project_id: ProjectId::parse(PROJECT_ID).unwrap(),
        task_id: None,
        run_id: None,
        issued_at,
        expires_at: Timestamp::from_unix_millis(issued_at.unix_millis() + 30_000).unwrap(),
        payload: CommandPayload::DesignRender(invalid_payload),
    };
    let (context, _rx) = context_for(&fixture, envelope, Cancellation::new());
    let result = handler.handle(context).await;
    assert_eq!(result.status, CommandResultStatus::Failed);
    let error = result.error.unwrap();
    assert_eq!(error.code, "config_invalid");
    assert_eq!(error.classification, ProtocolFailureClass::Task);

    // Unknown adapter -> renderer_stale_build infrastructure.
    let mut envelope = fixture.design_render_envelope("success", &[], RenderLimits::default());
    if let CommandPayload::DesignRender(payload) = &mut envelope.payload {
        payload.adapter = RendererAdapter::PlaywrightWeb;
    }
    let (context, _rx) = context_for(&fixture, envelope, Cancellation::new());
    let result = handler.handle(context).await;
    assert_eq!(result.status, CommandResultStatus::Failed);
    let error = result.error.unwrap();
    assert_eq!(error.code, "renderer_stale_build");
    assert!(
        error.message.contains("playwright-web"),
        "{}",
        error.message
    );
    assert!(error.message.contains("design.render"));
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    assert_eq!(uploader.attempts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn worker_design_render_rejects_inconsistent_receipts_before_declaration() {
    let fixture = WorkerFixture::new("bad-receipt");
    for mode in [
        UploaderMode::Mismatch(|r| r.path.clear()),
        UploaderMode::Mismatch(|r| r.path = "variants/desktop/index.html".into()),
        UploaderMode::Mismatch(|r| r.path = format!("other/{}", r.path)),
        UploaderMode::Mismatch(|r| r.path = "out/variants/desktop/other.html".into()),
        UploaderMode::Mismatch(|r| r.kind = "asset".into()),
        UploaderMode::Mismatch(|r| r.mime = "text/plain".into()),
        UploaderMode::Mismatch(|r| r.size_bytes += 1),
        UploaderMode::Mismatch(|r| {
            r.sha256 = Sha256Hash::parse(&atrium_core::renderer::sha256_wire(b"wrong")).unwrap()
        }),
    ] {
        let uploader = TestUploader::new(mode);
        let handler = fixture.handler(uploader.clone(), Arc::new(AtomicUsize::new(0)));
        let envelope = fixture.design_render_envelope("success", &[], RenderLimits::default());
        let (context, mut rx) = context_for(&fixture, envelope, Cancellation::new());
        let result = handler.handle(context).await;
        assert_eq!(uploader.uploads().len(), 1);
        assert_eq!(result.status, CommandResultStatus::Failed);
        assert!(result.result.is_none() && result.artifacts.is_empty());
        let error = result.error.unwrap();
        assert_eq!(error.code, "artifact_io_failed");
        assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
        assert!(!error.retryable);
        assert!(
            !drain_events(&mut rx)
                .iter()
                .any(|e| e.event_type == WorkerRunEventType::RunArtifactDeclared)
        );
    }
}

#[tokio::test]
async fn worker_design_render_upload_failure_and_unconfigured_uploader_fail_closed() {
    let fixture = WorkerFixture::new("upload-fail");
    let inner_calls = Arc::new(AtomicUsize::new(0));
    let fail_uploader = TestUploader::new(UploaderMode::Fail);
    let handler = fixture.handler(fail_uploader.clone(), Arc::clone(&inner_calls));
    let envelope = fixture.design_render_envelope("success", &[], RenderLimits::default());
    let (context, _rx) = context_for(&fixture, envelope, Cancellation::new());
    let result = handler.handle(context).await;
    assert_eq!(result.status, CommandResultStatus::Failed);
    assert!(result.result.is_none());
    let error = result.error.unwrap();
    assert_eq!(error.code, "artifact_io_failed");
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    assert!(error.retryable);
    assert_eq!(fail_uploader.attempts.load(Ordering::SeqCst), 1);
    assert!(fail_uploader.uploads().is_empty());

    // Unconfigured default uploader (P4-01 integration pending) fails closed.
    let git = find_git();
    let workspace_root = fixture.config.tmp_root().join("render-workspaces-2");
    fs::create_dir_all(&workspace_root).unwrap();
    let mut config = OrchestratorConfig::new(workspace_root, git);
    config.sandbox = SandboxConfig {
        mode: RendererSandboxMode::Process,
        ..SandboxConfig::default()
    };
    let mut registry = RendererRegistry::new();
    registry
        .register(
            AdapterDescriptor::new(
                RendererAdapter::StaticHtml,
                env!("CARGO_PKG_VERSION"),
                vec![1],
                vec![
                    atrium_contracts::renderer::RenderAction::Validate,
                    atrium_contracts::renderer::RenderAction::Render,
                ],
                find_worker_fake_adapter(),
                vec!["--adapter".to_owned()],
            )
            .unwrap(),
        )
        .unwrap();
    let service = RendererService::custom(
        registry,
        config,
        Arc::new(UnconfiguredRenderArtifactUploader),
        "any",
    )
    .unwrap();
    let inner: Arc<dyn CommandHandler> = Arc::new(RecordingInnerHandler {
        calls: Arc::clone(&inner_calls),
    });
    let unconfigured = RendererDispatchHandler::new(inner, Arc::new(service));
    let envelope = fixture.design_render_envelope("success", &[], RenderLimits::default());
    let (context, _rx) = context_for(&fixture, envelope, Cancellation::new());
    let result = unconfigured.handle(context).await;
    assert_eq!(result.status, CommandResultStatus::Failed);
    let error = result.error.unwrap();
    assert_eq!(error.code, "artifact_io_failed");
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    assert!(!error.retryable);
    assert!(error.message.contains("not configured"));
}

#[tokio::test]
async fn worker_design_render_cancellation_kills_process_and_skips_upload() {
    let fixture = WorkerFixture::new("cancel");
    let uploader = TestUploader::new(UploaderMode::Success);
    let inner_calls = Arc::new(AtomicUsize::new(0));
    let handler = Arc::new(fixture.handler(uploader.clone(), Arc::clone(&inner_calls)));
    let envelope = fixture.design_render_envelope("hang", &[], RenderLimits::default());
    let cancellation = Cancellation::new();
    let (context, _rx) = context_for(&fixture, envelope, cancellation.clone());
    let cancel_clone = cancellation.clone();
    let task = tokio::spawn(async move { handler.handle(context).await });
    tokio::time::sleep(Duration::from_millis(180)).await;
    let started = Instant::now();
    cancel_clone.cancel(atrium_worker::runtime::CommandCancelReason::LeaseLost);
    let result = tokio::time::timeout(Duration::from_secs(8), task)
        .await
        .expect("handler returned after cancel")
        .expect("join");
    assert!(started.elapsed() < Duration::from_secs(6));
    assert_eq!(result.status, CommandResultStatus::Cancelled);
    assert!(result.result.is_none());
    assert!(uploader.uploads().is_empty());
    assert_eq!(uploader.attempts.load(Ordering::SeqCst), 0);

    // Cancellation while an upload is in flight: handler stops and no result is produced.
    let hang_uploader = TestUploader::new(UploaderMode::Hang);
    let handler = Arc::new(fixture.handler(hang_uploader.clone(), Arc::clone(&inner_calls)));
    let envelope = fixture.design_render_envelope("success", &[], RenderLimits::default());
    let cancellation = Cancellation::new();
    let (context, _rx) = context_for(&fixture, envelope, cancellation.clone());
    let cancel_clone = cancellation.clone();
    let task = tokio::spawn(async move { handler.handle(context).await });
    tokio::time::timeout(Duration::from_secs(8), hang_uploader.started.notified())
        .await
        .expect("upload started");
    let started = Instant::now();
    cancel_clone.cancel(atrium_worker::runtime::CommandCancelReason::LeaseLost);
    let result = tokio::time::timeout(Duration::from_secs(4), task)
        .await
        .expect("handler returned after upload cancel")
        .expect("join");
    assert!(started.elapsed() < Duration::from_secs(3));
    assert_eq!(result.status, CommandResultStatus::Cancelled);
    assert!(result.result.is_none());
    assert_eq!(hang_uploader.attempts.load(Ordering::SeqCst), 1);
    assert!(hang_uploader.uploads().is_empty());
}

#[tokio::test]
async fn worker_design_render_bounds_events_delegates_and_reports_runtime_capabilities() {
    let fixture = WorkerFixture::new("events");
    let uploader = TestUploader::new(UploaderMode::Success);
    let inner_calls = Arc::new(AtomicUsize::new(0));
    let handler = fixture.handler(uploader, Arc::clone(&inner_calls));
    let envelope = fixture.design_render_envelope("many_logs", &[], RenderLimits::default());
    let (context, mut rx) = context_for(&fixture, envelope, Cancellation::new());
    let result = handler.handle(context).await;
    assert_eq!(result.status, CommandResultStatus::Succeeded);
    let events = drain_events(&mut rx);
    let adapter_logs: Vec<&WorkerRunEvent> = events
        .iter()
        .filter(|event| event.event_type == WorkerRunEventType::RunLog)
        .collect();
    assert!(
        adapter_logs.len() <= atrium_worker::renderer::MAX_FORWARDED_RENDER_EVENTS + 4,
        "too many forwarded logs: {}",
        adapter_logs.len()
    );
    assert!(adapter_logs.len() >= 10);
    for event in &events {
        if let Some(message) = event.payload.get("message").and_then(Value::as_str) {
            assert!(message.chars().count() <= 1000);
            assert!(!message.contains(LEASE_TOKEN));
        }
    }

    // Delegation to the wrapped P2-06 executor for non-render command kinds.
    let issued_at = Timestamp::now().unwrap();
    let update_payload = WorkerUpdateCommandPayload {
        target_version: "0.2.0".to_owned(),
        expected_commit: "abcdef1234567890".to_owned(),
        artifact_url: "https://example.invalid/worker.tar".to_owned(),
        sha256: Sha256Hash::parse(
            "sha256:1111111111111111111111111111111111111111111111111111111111111111",
        )
        .unwrap(),
        signature: "test-signature".to_owned(),
        restart_policy: WorkerRestartPolicy::DrainThenRestart,
        drain_timeout_ms: 1000,
    };
    let envelope = CommandEnvelope {
        protocol_version: WORKER_PROTOCOL_VERSION,
        command_id: CommandId::parse(COMMAND_ID).unwrap(),
        idempotency_key: "worker.update:1".to_owned(),
        attempt: 1,
        kind: atrium_contracts::worker::CommandKind::WorkerUpdate,
        lease_id: LeaseId::parse(LEASE_ID).unwrap(),
        lease_token: LEASE_TOKEN.to_owned(),
        project_id: ProjectId::parse(PROJECT_ID).unwrap(),
        task_id: None,
        run_id: None,
        issued_at,
        expires_at: Timestamp::from_unix_millis(issued_at.unix_millis() + 30_000).unwrap(),
        payload: CommandPayload::WorkerUpdate(update_payload),
    };
    let (context, _rx) = context_for(&fixture, envelope, Cancellation::new());
    let result = handler.handle(context).await;
    assert_eq!(result.status, CommandResultStatus::Failed);
    assert_eq!(result.error.unwrap().code, "inner_called");
    assert_eq!(inner_calls.load(Ordering::SeqCst), 1);

    // Runtime builder wires design.render command kind, renderer registrations and sandbox modes.
    let runtime = WorkerRuntime::new(
        fixture.config.clone(),
        Arc::new(RendererDispatchHandler::new(
            Arc::new(RecordingInnerHandler {
                calls: Arc::clone(&inner_calls),
            }),
            Arc::new(
                RendererService::custom(
                    {
                        let mut registry = RendererRegistry::new();
                        registry
                            .register(
                                AdapterDescriptor::new(
                                    RendererAdapter::StaticHtml,
                                    env!("CARGO_PKG_VERSION"),
                                    vec![1],
                                    vec![atrium_contracts::renderer::RenderAction::Render],
                                    find_worker_fake_adapter(),
                                    vec!["--adapter".to_owned()],
                                )
                                .unwrap(),
                            )
                            .unwrap();
                        registry
                    },
                    {
                        let workspace_root = fixture.config.tmp_root().join("runtime-render");
                        fs::create_dir_all(&workspace_root).unwrap();
                        let mut config = OrchestratorConfig::new(workspace_root, find_git());
                        config.sandbox = SandboxConfig {
                            mode: RendererSandboxMode::Process,
                            ..SandboxConfig::default()
                        };
                        config
                    },
                    TestUploader::new(UploaderMode::Success),
                    "any",
                )
                .unwrap(),
            ),
        )),
    )
    .expect("runtime");
    let initial_digest = runtime.capabilities_digest().to_owned();
    let mut runtime = runtime
        .with_command_kinds(vec![
            atrium_contracts::worker::CommandKind::RunTask,
            atrium_contracts::worker::CommandKind::MergeRun,
            atrium_contracts::worker::CommandKind::DesignRender,
        ])
        .with_renderers(vec![atrium_contracts::renderer::RendererRegistration {
            name: RendererAdapter::StaticHtml,
            adapter_version: env!("CARGO_PKG_VERSION").to_owned(),
            protocol_versions: vec![1],
        }])
        .with_sandbox_modes(vec![SandboxMode::Process]);
    assert!(
        runtime
            .capabilities()
            .command_kinds
            .contains(&atrium_contracts::worker::CommandKind::DesignRender)
    );
    assert_eq!(runtime.capabilities().renderers.len(), 1);
    assert_eq!(
        runtime.capabilities().renderers[0].name,
        RendererAdapter::StaticHtml
    );
    assert_eq!(runtime.capabilities().sandboxes, vec![SandboxMode::Process]);
    assert_ne!(runtime.capabilities_digest(), initial_digest);
    assert!(runtime.capabilities_digest().starts_with("sha256:"));
    use atrium_contracts::worker::CommandKind;
    for renderers in [
        vec![],
        vec![atrium_contracts::renderer::RendererRegistration {
            name: RendererAdapter::StaticHtml,
            adapter_version: "0.1.0".to_owned(),
            protocol_versions: vec![99],
        }],
    ] {
        runtime = runtime
            .with_command_kinds(vec![CommandKind::DesignGenerate, CommandKind::DesignRender])
            .with_renderers(renderers);
        assert_eq!(
            runtime.capabilities().command_kinds,
            [CommandKind::DesignGenerate]
        );
    }
    let _ = RenderRequestId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20").unwrap();
    let _ = RUN_ID;
    let _ = TASK_ID;
}
