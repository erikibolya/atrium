//! Portable fake renderer adapter used by worker P4-02 end-to-end tests (`harness = false`).
//!
//! Invoked with `--adapter` by the worker bridge; behaviour is selected via
//! `adapter_config.mode` (`success`, `many_logs`, `error_task`, `error_infra`,
//! `error_mismatch`, `error_secret`, `hang`, `crash`).
#![allow(clippy::all, clippy::pedantic)]

use std::io::{self, Write as _};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use atrium_contracts::renderer::{
    AdapterDescriptor, AdapterMessage, LogLevel, MANIFEST_VERSION, RENDERER_PROTOCOL_VERSION,
    RenderArtifact, RenderArtifactKind, RenderManifest, RenderPhase, RenderRequest,
    RenderVariantManifest, RendererAdapter, RendererError, RendererErrorCode,
};
use atrium_contracts::time::Timestamp;
use atrium_core::renderer::sha256_wire;
use serde_json::Value;

fn emit(message: &AdapterMessage) {
    if let Ok(line) = serde_json::to_string(message) {
        let mut out = io::stdout().lock();
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    }
}

fn emit_error(code: RendererErrorCode, message: &str) -> ExitCode {
    emit(&AdapterMessage::Error {
        error: RendererError::new(code, false, message),
    });
    ExitCode::SUCCESS
}

fn now() -> Timestamp {
    Timestamp::now()
        .unwrap_or_else(|_| Timestamp::from_unix_millis(0).unwrap_or_else(|_| unreachable!()))
}

fn run() -> ExitCode {
    let mut line = String::new();
    if io::stdin().read_line(&mut line).is_err() || line.trim().is_empty() {
        return emit_error(RendererErrorCode::ProtocolError, "Missing render request.");
    }
    let Ok(request) = serde_json::from_str::<RenderRequest>(line.trim()) else {
        return emit_error(RendererErrorCode::ProtocolError, "Invalid render request.");
    };
    let mode = request
        .adapter_config
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or("success");
    let secret = request
        .adapter_config
        .get("secret")
        .and_then(Value::as_str)
        .unwrap_or("TEST_FakeSecret");
    match mode {
        "error_task" => return emit_error(RendererErrorCode::BuildFailed, "Fixture build failed."),
        "error_infra" => return emit_error(RendererErrorCode::Timeout, "Fixture timeout."),
        "error_mismatch" => {
            emit(&AdapterMessage::Error {
                error: RendererError {
                    code: RendererErrorCode::BuildFailed,
                    classification: atrium_contracts::domain::ProtocolFailureClass::Infrastructure,
                    retryable: false,
                    message: "Mismatched classification.".to_owned(),
                    details: serde_json::Map::new(),
                },
            });
            return ExitCode::SUCCESS;
        }
        "error_secret" => {
            emit(&AdapterMessage::Error {
                error: RendererError {
                    code: RendererErrorCode::BuildFailed,
                    classification: atrium_contracts::domain::ProtocolFailureClass::Task,
                    retryable: false,
                    message: format!("build failed with {secret}"),
                    details: serde_json::Map::new(),
                },
            });
            return ExitCode::SUCCESS;
        }
        "hang" => {
            emit(&AdapterMessage::Progress {
                phase: RenderPhase::Build,
                percent: 10.0,
            });
            std::thread::sleep(Duration::from_secs(30));
            return ExitCode::SUCCESS;
        }
        "crash" => return ExitCode::from(7),
        _ => {}
    }
    let log_count = if mode == "many_logs" { 300 } else { 1 };
    for index in 0..log_count {
        emit(&AdapterMessage::Log {
            level: LogLevel::Info,
            message: format!("fixture log {index} {secret}"),
        });
    }
    emit(&AdapterMessage::Progress {
        phase: RenderPhase::Render,
        percent: 50.0,
    });
    let output_dir = PathBuf::from(&request.output_dir);
    let mut artifacts = Vec::new();
    let mut variants = Vec::new();
    for variant in &request.variants {
        let relative = format!("variants/{}/index.html", variant.id);
        let html = format!(
            "<!doctype html><html><body><h1>{}</h1><script>alert(1)</script></body></html>",
            variant.name.replace('<', "&lt;")
        );
        let path = output_dir.join(&relative);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if std::fs::write(&path, html.as_bytes()).is_err() {
            return emit_error(RendererErrorCode::ArtifactIoFailed, "Fixture write failed.");
        }
        let bytes = std::fs::read(&path).unwrap_or_default();
        let sha = sha256_wire(&bytes);
        artifacts.push(RenderArtifact {
            path: relative.clone(),
            kind: RenderArtifactKind::PreviewHtml,
            mime: "text/html".to_owned(),
            sha256: atrium_contracts::ids::Sha256Hash::parse(&sha)
                .unwrap_or_else(|_| unreachable!()),
            size_bytes: bytes.len() as u64,
            variant_id: Some(variant.id.clone()),
        });
        variants.push(RenderVariantManifest {
            id: variant.id.clone(),
            name: variant.name.clone(),
            viewport: variant.viewport.clone(),
            route: variant.route.clone(),
            preview_path: relative.clone(),
            screenshot_path: None,
            artifact_paths: vec![relative],
            warnings: Vec::new(),
        });
    }
    let manifest = RenderManifest {
        manifest_version: MANIFEST_VERSION,
        request_id: request.request_id,
        adapter: AdapterDescriptor {
            name: RendererAdapter::StaticHtml,
            version: env!("CARGO_PKG_VERSION").to_owned(),
            protocol_version: RENDERER_PROTOCOL_VERSION,
        },
        source_commit: request.project.source_commit.clone(),
        generated_at: now(),
        variants,
        artifacts,
        warnings: Vec::new(),
        metadata: serde_json::Map::new(),
    };
    emit(&AdapterMessage::Progress {
        phase: RenderPhase::Normalize,
        percent: 100.0,
    });
    emit(&AdapterMessage::Result { manifest });
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    if std::env::args().any(|arg| arg == "--adapter") {
        return run();
    }
    ExitCode::SUCCESS
}
