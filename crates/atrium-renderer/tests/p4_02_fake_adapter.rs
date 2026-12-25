//! Synthetic renderer adapter for orchestrator/protocol tests (`harness = false`).
//!
//! This is a test-only executable target, never a production adapter. Tests register it with
//! `args = ["--adapter"]`; behaviour is selected via `adapter_config.mode`.
#![allow(clippy::all, clippy::pedantic)]

use std::collections::BTreeMap;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use atrium_contracts::renderer::{
    AdapterDescriptor, AdapterMessage, LogLevel, MANIFEST_VERSION, RENDERER_PROTOCOL_VERSION,
    RenderAction, RenderArtifact, RenderArtifactKind, RenderManifest, RenderPhase, RenderRequest,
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

fn adapter_descriptor(version: &str) -> AdapterDescriptor {
    AdapterDescriptor {
        name: RendererAdapter::StaticHtml,
        version: version.to_owned(),
        protocol_version: RENDERER_PROTOCOL_VERSION,
    }
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), ()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|_| ())?;
    }
    std::fs::write(path, bytes).map_err(|_| ())
}

struct WrittenArtifact {
    relative: String,
    bytes: Vec<u8>,
    kind: RenderArtifactKind,
    mime: String,
}

fn base_manifest(
    request: &RenderRequest,
    variant_ids: &[String],
    artifacts: &[WrittenArtifact],
    override_version: Option<&str>,
    warnings: Vec<String>,
) -> RenderManifest {
    let mut artifact_entries = Vec::new();
    let mut by_variant: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for written in artifacts {
        let sha = sha256_wire(&written.bytes);
        let variant_id = written
            .relative
            .split('/')
            .nth(1)
            .unwrap_or("desktop")
            .to_owned();
        let entry = RenderArtifact {
            path: written.relative.clone(),
            kind: written.kind,
            mime: written.mime.clone(),
            sha256: atrium_contracts::ids::Sha256Hash::parse(&sha)
                .unwrap_or_else(|_| unreachable!()),
            size_bytes: written.bytes.len() as u64,
            variant_id: Some(variant_id.clone()),
        };
        by_variant
            .entry(variant_id)
            .or_default()
            .push(written.relative.clone());
        artifact_entries.push(entry);
    }
    artifact_entries.sort_by(|left, right| left.path.cmp(&right.path));
    let mut variants = Vec::new();
    for variant_id in variant_ids {
        let Some(requested) = request
            .variants
            .iter()
            .find(|variant| &variant.id == variant_id)
        else {
            continue;
        };
        let mut paths = by_variant.get(variant_id).cloned().unwrap_or_default();
        paths.sort();
        let preview_path = paths
            .iter()
            .find(|path| path.ends_with(".html"))
            .cloned()
            .unwrap_or_else(|| format!("variants/{variant_id}/index.html"));
        variants.push(RenderVariantManifest {
            id: requested.id.clone(),
            name: requested.name.clone(),
            viewport: requested.viewport.clone(),
            route: requested.route.clone(),
            preview_path,
            screenshot_path: None,
            artifact_paths: paths,
            warnings: Vec::new(),
        });
    }
    RenderManifest {
        manifest_version: MANIFEST_VERSION,
        request_id: request.request_id,
        adapter: adapter_descriptor(override_version.unwrap_or(env!("CARGO_PKG_VERSION"))),
        source_commit: request.project.source_commit.clone(),
        generated_at: now(),
        variants,
        artifacts: artifact_entries,
        warnings,
        metadata: serde_json::Map::new(),
    }
}

fn preview_html(body: &str) -> String {
    format!("<!doctype html><html><body>{body}</body></html>")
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
        .unwrap_or("TEST_DefaultSecret");
    match mode {
        "error_task" => return emit_error(RendererErrorCode::BuildFailed, "Fixture build failed."),
        "error_infra" => return emit_error(RendererErrorCode::Timeout, "Fixture timeout."),
        "error_infra_stale" => {
            return emit_error(
                RendererErrorCode::RendererStaleBuild,
                "Fixture stale renderer.",
            );
        }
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
            eprintln!(
                "stderr leak {secret} and host path {cwd}",
                cwd = std::env::current_dir().unwrap_or_default().display()
            );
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
        "malformed" => {
            println!("{{not-json {secret}");
            return ExitCode::SUCCESS;
        }
        "no_terminal" => return ExitCode::SUCCESS,
        "crash" => return ExitCode::from(7),
        "binary_junk" => {
            let mut out = io::stdout().lock();
            let _ = out.write_all(&[0xff, 0xfe, b'\n']);
            let _ = out.flush();
            return ExitCode::SUCCESS;
        }
        "bad_percent" => {
            emit(&AdapterMessage::Progress {
                phase: RenderPhase::Render,
                percent: 150.0,
            });
            return ExitCode::SUCCESS;
        }
        "extra_terminal" => {
            let artifacts = Vec::new();
            let manifest = base_manifest(&request, &[], &artifacts, None, Vec::new());
            emit(&AdapterMessage::Result {
                manifest: manifest.clone(),
            });
            emit(&AdapterMessage::Result { manifest });
            return ExitCode::SUCCESS;
        }
        "hang" | "fork" => {
            emit(&AdapterMessage::Progress {
                phase: RenderPhase::Build,
                percent: 25.0,
            });
            #[cfg(unix)]
            if mode == "fork" {
                let marker = request
                    .adapter_config
                    .get("marker")
                    .and_then(Value::as_str)
                    .unwrap_or("atrium-fake-grandchild");
                let _ = std::process::Command::new("sh")
                    .arg("-c")
                    .arg("sleep 60")
                    .arg(marker)
                    .spawn();
            }
            if mode == "hang" {
                let _ = io::stdout().flush();
            }
            std::thread::sleep(Duration::from_secs(60));
            return ExitCode::SUCCESS;
        }
        "oversize_stdout" => {
            for _ in 0..200 {
                emit(&AdapterMessage::Log {
                    level: LogLevel::Info,
                    message: "x".repeat(200),
                });
            }
            return ExitCode::SUCCESS;
        }
        "oversize_stderr" => {
            for _ in 0..200 {
                eprintln!("{}", "e".repeat(200));
            }
            return ExitCode::SUCCESS;
        }
        #[cfg(unix)]
        "oversize_stdout_after_exit" | "oversize_stderr_after_exit" | "exit_hold" => {
            // Exiting the adapter before the inherited pipe closes reproduces the race where
            // `wait_task` is completed while stdout/stderr are still being drained.
            let script = match mode {
                "oversize_stdout_after_exit" => {
                    "/bin/sleep 0.2; i=0; while [ $i -lt 100 ]; do printf '%0200d' 0; i=$((i+1)); done"
                }
                "oversize_stderr_after_exit" => {
                    "/bin/sleep 0.2; i=0; while [ $i -lt 100 ]; do printf '%0200d' 0 >&2; i=$((i+1)); done"
                }
                _ => "/bin/sleep 5",
            };
            let _ = std::process::Command::new("/bin/sh")
                .arg("-c")
                .arg(script)
                .spawn();
            return ExitCode::SUCCESS;
        }
        "validate_ok" => {
            let artifacts = Vec::new();
            let mut manifest = base_manifest(
                &request,
                &["desktop".to_owned()],
                &artifacts,
                None,
                Vec::new(),
            );
            // For validate we do not write artifacts; declare planned paths only.
            manifest.variants.clear();
            for variant in &request.variants {
                manifest.variants.push(RenderVariantManifest {
                    id: variant.id.clone(),
                    name: variant.name.clone(),
                    viewport: variant.viewport.clone(),
                    route: variant.route.clone(),
                    preview_path: format!("variants/{}/index.html", variant.id),
                    screenshot_path: None,
                    artifact_paths: vec![format!("variants/{}/index.html", variant.id)],
                    warnings: Vec::new(),
                });
            }
            emit(&AdapterMessage::Result { manifest });
            return ExitCode::SUCCESS;
        }
        "validate_writes" => {
            let output = PathBuf::from(&request.output_dir);
            let _ = write_file(&output.join("unexpected.txt"), b"oops");
            let mut manifest = base_manifest(&request, &[], &[], None, Vec::new());
            manifest.variants.clear();
            for variant in &request.variants {
                manifest.variants.push(RenderVariantManifest {
                    id: variant.id.clone(),
                    name: variant.name.clone(),
                    viewport: variant.viewport.clone(),
                    route: variant.route.clone(),
                    preview_path: format!("variants/{}/index.html", variant.id),
                    screenshot_path: None,
                    artifact_paths: vec![format!("variants/{}/index.html", variant.id)],
                    warnings: Vec::new(),
                });
            }
            emit(&AdapterMessage::Result { manifest });
            return ExitCode::SUCCESS;
        }
        _ => {}
    }

    if request.action == RenderAction::Validate {
        let manifest = base_manifest(&request, &[], &[], None, Vec::new());
        emit(&AdapterMessage::Result { manifest });
        return ExitCode::SUCCESS;
    }

    emit(&AdapterMessage::Log {
        level: LogLevel::Info,
        message: format!("fixture render {secret}"),
    });
    emit(&AdapterMessage::Progress {
        phase: RenderPhase::Render,
        percent: 50.0,
    });
    let output = PathBuf::from(&request.output_dir);
    let mut artifacts = Vec::new();
    let mut warnings = Vec::new();
    let override_version = match mode {
        "wrong_adapter_version" => Some("9.9.9"),
        _ => None,
    };

    if mode == "env_probe" || mode == "network_probe" || mode == "loopback_self" {
        let variant = request
            .variants
            .first()
            .map(|v| v.id.clone())
            .unwrap_or_else(|| "desktop".to_owned());
        let (file_name, report) = if mode == "env_probe" {
            let forbidden = [
                "TEST_HOST_SECRET",
                "DATABASE_URL",
                "SSH_AUTH_SOCK",
                "ATRIUM_WORKER_TOKEN",
                "DOCKER_HOST",
                "HOME_UNSET",
            ];
            let mut report = String::new();
            for key in [
                "HOME",
                "TMPDIR",
                "PATH",
                "DOTNET_ADD_GLOBAL_TOOLS_TO_PATH",
                "XDG_CACHE_HOME",
                "NUGET_PACKAGES",
            ] {
                report.push_str(&format!(
                    "{key}={}\n",
                    std::env::var(key).unwrap_or_default()
                ));
            }
            let leaked: Vec<&str> = forbidden
                .iter()
                .copied()
                .filter(|key| std::env::var_os(key).is_some())
                .collect();
            report.push_str(&format!("forbidden_present={}\n", leaked.join(",")));
            ("env.txt", report)
        } else if mode == "network_probe" {
            let target = request
                .adapter_config
                .get("target")
                .and_then(Value::as_str)
                .unwrap_or("127.0.0.1:9");
            let reachable = target
                .parse::<std::net::SocketAddr>()
                .ok()
                .is_some_and(|addr| {
                    std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(500)).is_ok()
                });
            ("network.txt", format!("reachable={reachable}\n"))
        } else {
            let bound = std::net::TcpListener::bind("127.0.0.1:0");
            let ok = bound.ok().is_some_and(|listener| {
                let addr = listener.local_addr().ok();
                addr.is_some_and(|addr| {
                    std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(500)).is_ok()
                })
            });
            ("loopback.txt", format!("loopback_self={ok}\n"))
        };
        let rel = format!("variants/{variant}/{file_name}");
        let _ = write_file(&output.join(&rel), report.as_bytes());
        artifacts.push(WrittenArtifact {
            relative: rel,
            bytes: report.into_bytes(),
            kind: RenderArtifactKind::Asset,
            mime: "text/plain".to_owned(),
        });
    }

    let marker = request
        .adapter_config
        .get("marker")
        .and_then(Value::as_str)
        .unwrap_or("");
    let body = if mode == "sanitize" {
        format!(
            "<h1>Hello</h1><script>alert('{secret}')</script><img src=\"https://evil.example/x.png\" onerror=\"alert(1)\"><iframe src=\"https://evil.example\"></iframe><div style=\"background:url(https://evil.example/x);color:red\">x</div>"
        )
    } else if mode == "manifest_warning_secret" {
        let cwd = std::env::current_dir()
            .unwrap_or_default()
            .display()
            .to_string();
        warnings.push(format!("leak {secret} root {cwd}"));
        "<h1>warning</h1>".to_owned()
    } else {
        format!(
            "<h1>{}</h1><p>{marker}</p>",
            request
                .variants
                .first()
                .map(|v| v.name.clone())
                .unwrap_or_default()
        )
    };
    let html = preview_html(&body);
    let mut declared_files = Vec::new();
    for variant in &request.variants {
        let relative = format!("variants/{}/index.html", variant.id);
        let path = output.join(&relative);
        if write_file(&path, html.as_bytes()).is_err() {
            return emit_error(RendererErrorCode::ArtifactIoFailed, "Fixture write failed.");
        }
        artifacts.push(WrittenArtifact {
            relative: relative.clone(),
            bytes: html.as_bytes().to_vec(),
            kind: RenderArtifactKind::PreviewHtml,
            mime: "text/html".to_owned(),
        });
        declared_files.push(relative);
    }
    match mode {
        "hash_mismatch" => {
            let mut manifest = base_manifest(
                &request,
                &variant_ids(&request),
                &artifacts,
                override_version,
                warnings,
            );
            if let Some(first) = manifest.artifacts.first_mut() {
                first.sha256 = atrium_contracts::ids::Sha256Hash::parse(&sha256_wire(b"wrong"))
                    .unwrap_or_else(|_| unreachable!());
            }
            emit(&AdapterMessage::Result { manifest });
            return ExitCode::SUCCESS;
        }
        "missing_file" => {
            let manifest = base_manifest(
                &request,
                &variant_ids(&request),
                &artifacts,
                override_version,
                warnings,
            );
            for path in &declared_files {
                let _ = std::fs::remove_file(output.join(path));
            }
            emit(&AdapterMessage::Result { manifest });
            return ExitCode::SUCCESS;
        }
        "undeclared" => {
            let _ = write_file(&output.join("variants/extra.txt"), b"undeclared");
            let manifest = base_manifest(
                &request,
                &variant_ids(&request),
                &artifacts,
                override_version,
                warnings,
            );
            emit(&AdapterMessage::Result { manifest });
            return ExitCode::SUCCESS;
        }
        "symlink" => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::symlink;
                let link_path = output.join("variants/link.html");
                let target = output.join("variants/desktop/index.html");
                let _ = symlink(&target, &link_path);
            }
            let manifest = base_manifest(
                &request,
                &variant_ids(&request),
                &artifacts,
                override_version,
                warnings,
            );
            emit(&AdapterMessage::Result { manifest });
            return ExitCode::SUCCESS;
        }
        "bad_mime" => {
            let mut manifest = base_manifest(
                &request,
                &variant_ids(&request),
                &artifacts,
                override_version,
                warnings,
            );
            if let Some(first) = manifest.artifacts.first_mut() {
                first.mime = "text/css".to_owned();
            }
            emit(&AdapterMessage::Result { manifest });
            return ExitCode::SUCCESS;
        }
        "wrong_request_id" => {
            let mut manifest = base_manifest(
                &request,
                &variant_ids(&request),
                &artifacts,
                override_version,
                warnings,
            );
            manifest.request_id = atrium_contracts::ids::RenderRequestId::parse(
                "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
            )
            .unwrap_or_else(|_| unreachable!());
            emit(&AdapterMessage::Result { manifest });
            return ExitCode::SUCCESS;
        }
        "wrong_variant_order" => {
            let mut manifest = base_manifest(
                &request,
                &variant_ids(&request),
                &artifacts,
                override_version,
                warnings,
            );
            if let Some(first) = manifest.variants.first_mut() {
                first.id = "other".to_owned();
            }
            emit(&AdapterMessage::Result { manifest });
            return ExitCode::SUCCESS;
        }
        "stderr_secret_success" => {
            eprintln!(
                "LEAK {secret} at {cwd}",
                cwd = std::env::current_dir().unwrap_or_default().display()
            );
            let manifest = base_manifest(
                &request,
                &variant_ids(&request),
                &artifacts,
                override_version,
                warnings,
            );
            emit(&AdapterMessage::Progress {
                phase: RenderPhase::Normalize,
                percent: 100.0,
            });
            emit(&AdapterMessage::Result { manifest });
            return ExitCode::SUCCESS;
        }
        _ => {}
    }
    let manifest = base_manifest(
        &request,
        &variant_ids(&request),
        &artifacts,
        override_version,
        warnings,
    );
    emit(&AdapterMessage::Progress {
        phase: RenderPhase::Normalize,
        percent: 100.0,
    });
    emit(&AdapterMessage::Result { manifest });
    ExitCode::SUCCESS
}

fn variant_ids(request: &RenderRequest) -> Vec<String> {
    request
        .variants
        .iter()
        .map(|variant| variant.id.clone())
        .collect()
}

fn main() -> ExitCode {
    if std::env::args().any(|arg| arg == "--adapter") {
        return run();
    }
    ExitCode::SUCCESS
}
