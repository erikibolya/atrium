//! Atrium headless worker binary entry point (P2-02 transport/runtime shell + P2-06 executor).
//!
//! The binary registers the real `run_task`/`merge_run` [`AtriumExecutor`] with the worker
//! runtime. The executor uses the P2-05 `OpenCode` HTTP+SSE adapter (launching the configured
//! `OpenCode` binary per session), the P2-03 worktree service and the P2-04 bounded command runner.

use std::process::ExitCode;
use std::sync::Arc;

use atrium_contracts::worker::CommandKind;
use atrium_worker::config::{WorkerConfig, build_commit, worker_version};
use atrium_worker::executor::AtriumExecutor;
use atrium_worker::renderer::RendererDispatchHandler;
use atrium_worker::renderer::upload::UnconfiguredRenderArtifactUploader;
use atrium_worker::runtime::WorkerRuntime;

const HELP: &str = "\
atrium-worker — Atrium headless worker (worker protocol v1)

USAGE:
  atrium-worker [--check-config]
  atrium-worker --version
  atrium-worker --help

OPTIONS:
  --check-config   Validate environment configuration and token file permissions, then exit
  --version        Print worker version and build commit (never a fabricated commit)
  -h, --help       Show this help

ENVIRONMENT (see deploy/wsl/worker.env.example):
  ATRIUM_SERVER_URL, ATRIUM_WORKER_NAME, ATRIUM_WORKER_TOKEN_FILE,
  ATRIUM_WORKER_DATA_DIR, ATRIUM_WORKER_REPO_ROOT, ATRIUM_WORKER_WORKTREE_ROOT,
  ATRIUM_WORKER_TMP_ROOT, ATRIUM_WORKER_TOOLCHAIN_PATH, ATRIUM_WORKER_OPENCODE_BIN,
  ATRIUM_WORKER_OPENCODE_CONFIG_DIR, ATRIUM_WORKER_RUNTIME, ATRIUM_WORKER_CAPACITY,
  ATRIUM_WORKER_POLL_INTERVAL_MS, ATRIUM_WORKER_HEARTBEAT_INTERVAL_MS,
  ATRIUM_WORKER_LEASE_TTL_MS, RUST_LOG

Secrets are read only from the mode-0600 token file and are never printed or logged.";

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("-h" | "--help") => {
            println!("{HELP}");
            return ExitCode::SUCCESS;
        }
        Some("-V" | "--version") => {
            println!("atrium-worker {} ({})", worker_version(), build_commit());
            return ExitCode::SUCCESS;
        }
        Some(arg) if arg != "--check-config" => {
            eprintln!("atrium-worker: unknown argument `{arg}` (use --help)");
            return ExitCode::from(2);
        }
        Some("--check-config") if args.len() > 1 => {
            eprintln!("atrium-worker: --check-config takes no additional arguments");
            return ExitCode::from(2);
        }
        _ => {}
    }
    let check_only = matches!(args.first().map(String::as_str), Some("--check-config"));
    let config = match WorkerConfig::from_env() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("atrium-worker: configuration error: {error}");
            return ExitCode::from(3);
        }
    };
    init_tracing(config.log_filter());
    if check_only {
        println!(
            "atrium-worker configuration ok: name={} server={} capacity={} runtime={} token_file={}",
            config.worker_name(),
            config.server_url(),
            config.capacity(),
            config.runtime().as_str(),
            config.token_file().display()
        );
        return ExitCode::SUCCESS;
    }

    let executor: Arc<dyn atrium_worker::runtime::CommandHandler> =
        Arc::new(AtriumExecutor::real());
    let renderer_handler = match RendererDispatchHandler::from_worker_config(
        &config,
        executor,
        Arc::new(UnconfiguredRenderArtifactUploader),
    ) {
        Ok(handler) => handler,
        Err(error) => {
            eprintln!("atrium-worker: renderer configuration error: {error}");
            return ExitCode::from(3);
        }
    };
    let command_kinds = vec![
        CommandKind::RunTask,
        CommandKind::MergeRun,
        CommandKind::DesignRender,
    ];
    let renderers = renderer_handler.registrations();
    let sandbox_modes = renderer_handler.sandbox_modes();
    let runtime = match WorkerRuntime::new(config, Arc::new(renderer_handler)) {
        Ok(runtime) => runtime
            .with_command_kinds(command_kinds)
            .with_renderers(renderers)
            .with_sandbox_modes(sandbox_modes),
        Err(error) => {
            eprintln!("atrium-worker: startup error: {error}");
            return ExitCode::from(3);
        }
    };
    match runtime.run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("atrium-worker: stopped: {error}");
            ExitCode::from(4)
        }
    }
}

fn init_tracing(log_filter: &str) {
    use tracing_subscriber::EnvFilter;
    let filter = EnvFilter::try_new(log_filter).unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
}
