//! Small operator/diagnostic CLI for `atrium-renderer` (version, adapter registry and honest
//! sandbox capability reporting). The worker invokes the orchestrator library directly; this
//! binary exists for packaging/version checks and CI environment diagnostics.

use std::process::ExitCode;

use atrium_renderer::registry::{
    blazor_static_package, playwright_web_package, static_html_package,
};
use atrium_renderer::sandbox::{SandboxConfig, probe_sandbox_capabilities, sandbox_mode_caveat};

const HELP: &str = "\
atrium-renderer — Atrium renderer orchestrator diagnostics

USAGE:
  atrium-renderer --version
  atrium-renderer --adapters
  atrium-renderer --sandbox-capabilities
  atrium-renderer --help

The renderer orchestrator itself is a library used by atrium-worker for `design.render`.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--version" | "-V") => {
            println!("atrium-renderer {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some("--adapters") => {
            let packages = [
                static_html_package(),
                playwright_web_package(),
                blazor_static_package(),
            ];
            match serde_json::to_string_pretty(&packages) {
                Ok(json) => {
                    println!("{json}");
                    ExitCode::SUCCESS
                }
                Err(_) => ExitCode::from(3),
            }
        }
        Some("--sandbox-capabilities") => {
            let config = SandboxConfig::default();
            let capabilities = probe_sandbox_capabilities(&config);
            let value = serde_json::json!({
                "bubblewrap": {
                    "available": capabilities.bubblewrap.available,
                    "version": capabilities.bubblewrap.version,
                    "reason": capabilities.bubblewrap.reason,
                },
                "docker": {
                    "available": capabilities.docker.available,
                    "version": capabilities.docker.version,
                    "reason": capabilities.docker.reason,
                },
                "process": {
                    "available": capabilities.process.available,
                    "reason": capabilities.process.reason,
                    "caveat": sandbox_mode_caveat(atrium_contracts::renderer::RendererSandboxMode::Process),
                },
                "available_modes": capabilities.available_mode_names(),
            });
            println!("{value}");
            ExitCode::SUCCESS
        }
        Some("-h" | "--help") | None => {
            println!("{HELP}");
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("atrium-renderer: unknown argument `{other}` (use --help)");
            ExitCode::from(2)
        }
    }
}
