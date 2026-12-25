#![allow(dead_code)]
#![allow(clippy::all, clippy::pedantic)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use atrium_contracts::common::Metadata;
use atrium_contracts::ids::{ProjectId, RenderRequestId};
use atrium_contracts::renderer::{
    RenderAction, RenderLimits, RenderProject, RenderRequest, RenderVariantRequest,
    RendererAdapter, RendererSanitizerPolicy, Viewport,
};
use atrium_core::renderer::RendererLimitCaps;
use atrium_renderer::registry::{AdapterDescriptor, RendererRegistry};
use atrium_renderer::sandbox::{SandboxConfig, sandbox_config_from_lookup};
use atrium_renderer::{Orchestrator, OrchestratorConfig};

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

pub const REQUEST_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20";
pub const PROJECT_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00";

pub fn unique_temp(label: &str) -> PathBuf {
    let seq = NEXT_TEMP.fetch_add(1, Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!(
        "atrium-render-test-{label}-{}-{seq}",
        std::process::id()
    ));
    let _ = remove_force(&root);
    fs::create_dir_all(&root).expect("create temp root");
    fs::canonicalize(&root).expect("canonical temp root")
}

pub fn remove_force(path: &Path) {
    let _ = atrium_renderer::workspace::remove_dir_force(path);
}

pub fn find_git() -> PathBuf {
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

pub fn find_test_adapter() -> PathBuf {
    fn collect(dir: &Path, depth: usize, candidates: &mut Vec<PathBuf>) {
        if depth > 6 {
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
            } else if name.starts_with("p4_02_fake_adapter")
                && !name.ends_with(".d")
                && !name.ends_with(".pdb")
                && !name.contains(".rmeta")
                && path.is_file()
                && path
                    .to_string_lossy()
                    .to_ascii_lowercase()
                    .contains("atrium-renderer")
            {
                candidates.push(path);
            }
        }
    }
    let current = std::env::current_exe().expect("current exe");
    let parent = current.parent().expect("exe parent");
    let mut profile_dir = parent;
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
            "p4_02_fake_adapter test target not built under {}",
            profile_dir.display()
        )
    })
}

pub fn git_command(git: &Path, cwd: &Path, args: &[&str]) -> String {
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
        .expect("run git");
    assert!(
        output.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

pub fn create_fixture_repo(root: &Path) -> (PathBuf, String) {
    let git = find_git();
    let repo = root.join("repo");
    fs::create_dir_all(repo.join("styles")).unwrap();
    fs::create_dir_all(repo.join("assets")).unwrap();
    fs::create_dir_all(repo.join("keys")).unwrap();
    fs::write(
        repo.join("index.html"),
        "<!doctype html><html><head><link rel=\"stylesheet\" href=\"styles/site.css\"></head><body><h1>Fixture</h1><img src=\"assets/logo.svg\" alt=\"Logo\"></body></html>",
    )
    .unwrap();
    fs::write(repo.join("styles/site.css"), "body { color: #123456; }\n").unwrap();
    fs::write(
        repo.join("assets/logo.svg"),
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 10 10\"><rect width=\"10\" height=\"10\" fill=\"#14B8A6\"/></svg>",
    )
    .unwrap();
    fs::write(repo.join(".env"), "TEST_ENV_SECRET=should_not_leak\n").unwrap();
    fs::write(
        repo.join("keys/server.pem"),
        "-----BEGIN PRIVATE KEY-----\nTEST_PEM_SECRET\n-----END PRIVATE KEY-----\n",
    )
    .unwrap();
    fs::write(repo.join("id_rsa"), "TEST_SSH_KEY_SECRET\n").unwrap();
    fs::write(repo.join("credentials.json"), "{\"secret\":\"TEST_CRED\"}").unwrap();
    fs::write(repo.join(".gitignore"), "ignored.log\n").unwrap();
    git_command(&git, &repo, &["init", "-q"]);
    git_command(&git, &repo, &["add", "-A", "-f"]);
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
            "fixture",
        ],
    );
    let commit = git_command(&git, &repo, &["rev-parse", "HEAD"]);
    fs::write(repo.join("untracked.txt"), "untracked data").unwrap();
    fs::write(repo.join("ignored.log"), "ignored data").unwrap();
    (repo, commit)
}

pub fn metadata(entries: &[(&str, serde_json::Value)]) -> Metadata {
    let mut map = Metadata::new();
    for (key, value) in entries {
        map.insert((*key).to_owned(), value.clone());
    }
    map
}

pub fn request(
    commit: &str,
    action: RenderAction,
    adapter: RendererAdapter,
    adapter_config: Metadata,
) -> RenderRequest {
    RenderRequest {
        protocol_version: 1,
        request_id: RenderRequestId::parse(REQUEST_ID).unwrap(),
        action,
        adapter,
        adapter_config,
        project: RenderProject {
            project_id: ProjectId::parse(PROJECT_ID).unwrap(),
            source_dir: ".".to_owned(),
            source_commit: commit.to_owned(),
        },
        output_dir: "out".to_owned(),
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
        limits: RenderLimits::default(),
    }
}

pub fn fake_registry(fake_program: &Path) -> RendererRegistry {
    let mut registry = RendererRegistry::new();
    registry
        .register(
            AdapterDescriptor::new(
                RendererAdapter::StaticHtml,
                env!("CARGO_PKG_VERSION"),
                vec![1],
                vec![RenderAction::Validate, RenderAction::Render],
                fake_program.to_path_buf(),
                vec!["--adapter".to_owned()],
            )
            .expect("fake adapter descriptor"),
        )
        .expect("register fake adapter");
    registry
}

pub fn static_html_registry() -> RendererRegistry {
    let program = PathBuf::from(env!("CARGO_BIN_EXE_atrium-renderer-static-html"));
    RendererRegistry::with_static_html(program).expect("static-html registry")
}

pub fn orchestrator_config(
    render_root: &Path,
    git: &Path,
    mode: atrium_contracts::renderer::RendererSandboxMode,
) -> OrchestratorConfig {
    let mut config = OrchestratorConfig::new(render_root.to_path_buf(), git.to_path_buf());
    config.sandbox = SandboxConfig {
        mode,
        ..SandboxConfig::default()
    };
    config.sanitizer_policy = RendererSanitizerPolicy::default();
    config.limit_caps = RendererLimitCaps::default();
    config
}

pub fn orchestrator(
    root: &Path,
    git: &Path,
    registry: RendererRegistry,
    mode: atrium_contracts::renderer::RendererSandboxMode,
) -> Orchestrator {
    let render_root = root.join("render-workspaces");
    fs::create_dir_all(&render_root).unwrap();
    let mut config = orchestrator_config(&render_root, git, mode);
    if mode == atrium_contracts::renderer::RendererSandboxMode::Process {
        config.sandbox = sandbox_config_from_lookup(
            |key| match key {
                "ATRIUM_RENDERER_SANDBOX_MODE" => Some("process".to_owned()),
                _ => None,
            },
            Vec::new(),
        )
        .unwrap();
    }
    Orchestrator::new(registry, config).expect("orchestrator")
}
