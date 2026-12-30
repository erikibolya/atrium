//! Atrium headless worker binary entry point (P2-02 transport/runtime shell + P2-06 executor).
//!
//! The binary registers the real `run_task`/`merge_run` [`AtriumExecutor`] with the worker
//! runtime. The executor uses the P2-05 `OpenCode` HTTP+SSE adapter (launching the configured
//! `OpenCode` binary per session), the P2-03 worktree service and the P2-04 bounded command runner.

use std::process::ExitCode;
use std::sync::Arc;

use atrium_contracts::updates::PlatformExpectation;
use atrium_contracts::worker::CommandKind;
use atrium_worker::config::{WorkerConfig, build_commit, worker_version};
use atrium_worker::design_generation::DesignGenerationHandler;
use atrium_worker::executor::AtriumExecutor;
use atrium_worker::protocol::timestamp_now;
use atrium_worker::renderer::RendererDispatchHandler;
use atrium_worker::renderer::upload::HttpRenderArtifactUploader;
use atrium_worker::runtime::{RuntimeError, WorkerRuntime};
use atrium_worker::update::bridge::WorkerUpdateBridge;
use atrium_worker::update::gate::UpdateAwareExecutor;
use atrium_worker::update::policy::WorkerBuildProfile;
use atrium_worker::update::sync::CheckoutSyncPolicy;

const HELP: &str = "\
atrium-worker — Atrium headless worker (worker protocol v1)

USAGE:
  atrium-worker [--launch-managed] [--check-config]
  atrium-worker --disk-host DIRECTORY [--repo ROOT] [--publish-wsl DISTRO] [--trim-wsl DISTRO] [--once]
  atrium-worker --version
  atrium-worker --help

OPTIONS:
  --check-config   Validate environment configuration and token file permissions, then exit
  --launch-managed Linux only: enable one owner-approved worker upgrade (see P3-09-UPDATES.md)
  --disk-host      Publish free space on DIRECTORY's volume every 30 s; no worker token required
  --repo           Clean old ignored Cargo caches in linked ROOT/.tools worktrees
  --publish-wsl    Mirror the reading to ~/.atrium-disk in a running WSL distro
  --trim-wsl       Opt into online TRIM after space is reclaimed in a running WSL distro
  --once           Publish once, finish the optional local sweep and exit
  --version        Print worker version and build commit (never a fabricated commit)
  -h, --help       Show this help

ENVIRONMENT (see deploy/wsl/worker.env.example):
  ATRIUM_SERVER_URL, ATRIUM_WORKER_NAME, ATRIUM_WORKER_TOKEN_FILE,
  ATRIUM_WORKER_DATA_DIR, ATRIUM_WORKER_REPO_ROOT, ATRIUM_WORKER_WORKTREE_ROOT,
  ATRIUM_WORKER_TMP_ROOT, ATRIUM_WORKER_TOOLCHAIN_PATH, ATRIUM_WORKER_OPENCODE_BIN,
  ATRIUM_WORKER_OPENCODE_CONFIG_DIR, ATRIUM_WORKER_OPENCODE_ACCEPTED_VERSIONS,
  ATRIUM_WORKER_OPENCODE_MODELS, ATRIUM_WORKER_OPENCODE_MODEL,
  ATRIUM_WORKER_OPENCODE_SECRET_ENV, ATRIUM_WORKER_OPENAI_OAUTH, ATRIUM_WORKER_RUNTIME,
  ATRIUM_WORKER_CAPACITY, ATRIUM_WORKER_BUILD_CAPACITY, ATRIUM_WORKER_BUILD_CLEANUP,
  ATRIUM_WORKER_DISK_CLEAN_GIB, ATRIUM_WORKER_DISK_STOP_GIB, ATRIUM_WORKER_HOST_SPACE_FILE,
  ATRIUM_WORKER_SCCACHE_GIB, ATRIUM_WORKER_SCCACHE_PORT,
  ATRIUM_WORKER_POLL_INTERVAL_MS, ATRIUM_WORKER_HEARTBEAT_INTERVAL_MS,
  ATRIUM_WORKER_LEASE_TTL_MS, ATRIUM_WORKER_UPDATE_*, RUST_LOG

Secrets are read only from the mode-0600 token file and allowlisted secret env names; they are
never printed or logged.";

#[tokio::main]
#[allow(clippy::too_many_lines)]
async fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let managed = args.first().is_some_and(|arg| arg == "--launch-managed");
    if managed {
        args.remove(0);
        if !args.is_empty() && args != ["--check-config"] {
            eprintln!("atrium-worker: --launch-managed accepts only --check-config");
            return ExitCode::from(2);
        }
    }
    match args.first().map(String::as_str) {
        Some("--disk-host") => {
            return match atrium_worker::disk::run_host(&args[1..]) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("atrium-worker: disk host: {e}");
                    ExitCode::from(2)
                }
            };
        }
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
    let (update_bridge, update_config) = match WorkerUpdateBridge::for_launch(&config, managed) {
        Ok((bridge, update_config)) => (Arc::new(bridge), update_config),
        Err(error) => {
            eprintln!("atrium-worker: update configuration error: {error}");
            return ExitCode::from(3);
        }
    };
    #[cfg(target_os = "linux")]
    if managed && update_bridge.executor().launch_managed(check_only).is_err() {
        eprintln!("atrium-worker: managed release unavailable; inspect state before recovery");
        return ExitCode::from(3);
    }
    init_tracing(config.log_filter());
    tracing::info!(
        capacity = config.capacity(),
        recommended_capacity = config.recommended_capacity(),
        build_capacity = config.build_capacity(),
        "worker capacity configured"
    );
    if check_only {
        println!(
            "atrium-worker configuration ok: name={} server={} capacity={} recommended_capacity={} build_capacity={} runtime={} token_file={}",
            config.worker_name(),
            config.server_url(),
            config.capacity(),
            config.recommended_capacity(),
            config.build_capacity(),
            config.runtime().as_str(),
            config.token_file().display()
        );
        return ExitCode::SUCCESS;
    }

    let executor_impl = match config.runtime() {
        atrium_worker::config::WorkerRuntimeKind::Opencode => {
            AtriumExecutor::real_with_config(&config)
        }
        atrium_worker::config::WorkerRuntimeKind::Fake => {
            eprintln!(
                "atrium-worker: deterministic fake runtime enabled; this is not real OpenCode"
            );
            AtriumExecutor::fake()
        }
    };
    let executor: Arc<dyn atrium_worker::runtime::CommandHandler> = Arc::new(executor_impl);
    let uploader: Arc<dyn atrium_worker::renderer::upload::RenderArtifactUploader> =
        match HttpRenderArtifactUploader::from_config(&config) {
            Ok(uploader) => Arc::new(uploader),
            Err(error) => {
                eprintln!(
                    "atrium-worker: renderer uploader configuration error: {}",
                    error.message
                );
                return ExitCode::from(3);
            }
        };
    let renderer_handler =
        match RendererDispatchHandler::from_worker_config(&config, executor, Arc::clone(&uploader))
        {
            Ok(handler) => handler,
            Err(error) => {
                eprintln!("atrium-worker: renderer configuration error: {error}");
                return ExitCode::from(3);
            }
        };
    let renderers = renderer_handler.registrations();
    let sandbox_modes = renderer_handler.sandbox_modes();
    let generation_handler: Arc<dyn atrium_worker::runtime::CommandHandler> = Arc::new(
        DesignGenerationHandler::real(Arc::new(renderer_handler), uploader),
    );
    // with_renderers filters DesignRender before registration and claim.
    let command_kinds = vec![
        CommandKind::RunTask,
        CommandKind::MergeRun,
        CommandKind::DesignRender,
        CommandKind::DesignGenerate,
        CommandKind::WorkerUpdate,
    ];
    let checkout_sync_policy = CheckoutSyncPolicy {
        allow_local_remote: update_config.allow_local_remote,
        credential_helper: update_config.credential_helper.clone(),
    };
    let update_dispatcher = update_bridge.dispatcher();
    let update_executor = update_bridge.executor();
    let update_profile = WorkerBuildProfile::current(renderers.clone());
    let clock: Arc<dyn Fn() -> atrium_contracts::time::Timestamp + Send + Sync> =
        Arc::new(timestamp_now);
    let handler: Arc<dyn atrium_worker::runtime::CommandHandler> =
        Arc::new(UpdateAwareExecutor::new(
            generation_handler,
            update_profile,
            PlatformExpectation::default(),
            update_executor,
            update_dispatcher,
            clock,
        ));
    let runtime = match WorkerRuntime::new(config, handler) {
        Ok(runtime) => runtime
            .with_command_kinds(command_kinds)
            .with_renderers(renderers)
            .with_sandbox_modes(sandbox_modes)
            .with_updates(update_bridge)
            .with_checkout_sync_policy(checkout_sync_policy)
            .with_delete_cleanup_polling(),
        Err(error) => {
            eprintln!("atrium-worker: startup error: {error}");
            return ExitCode::from(3);
        }
    };
    match runtime.run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(RuntimeError::RestartRequired { exit_code }) => {
            ExitCode::from(u8::try_from(exit_code).unwrap_or(75))
        }
        Err(
            error @ (RuntimeError::Config(_)
            | RuntimeError::Auth(_)
            | RuntimeError::ProtocolUnsupported(_)
            | RuntimeError::Revoked
            | RuntimeError::UpdateRejected
            | RuntimeError::UpdateReconciliation
            | RuntimeError::UpdateDeliveryExhausted),
        ) => {
            eprintln!("atrium-worker: stopped: {error}");
            ExitCode::from(3)
        }
        Err(error @ RuntimeError::Transport(_)) => {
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
