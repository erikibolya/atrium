//! Exercise the private HTTPS adapter without exporting a production trust override.

use super::{key, keys, sign};
use crate::p3_09_support::{
    EXPECTED_COMMIT, RecordingDrainGate, TARGET_VERSION, TestEnv, fixture_bundle, seed_old_release,
    wire_ts,
};
use atrium_worker::exec::CancelToken;
use atrium_worker::update::{
    ExitForRestartRequester, RestartOutcome, RestartPlan, RestartRequester, UpdateArtifactFetcher,
    UpdateExecutor, UpdateFailure, UpdateVerifierConfig, install, policy, read_current_pointer,
};
use delivery::{Approval, MANIFEST_PIN_ENV, RELEASE_BASE_ENV, RESTART_APPROVAL_ENV};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

// Compile the very same private transport under cfg(test). Cargo integration
// tests link the library without cfg(test), so its trust store stays untouched.
#[path = "../../src/update/delivery.rs"]
mod delivery;
#[cfg(target_os = "linux")]
#[path = "managed.rs"]
mod managed;
#[path = "tls.rs"]
mod tls;

// Observe the executor's actual shutdown token without exposing it in the library.
struct ObservedTransport {
    inner: Approval,
    shutdown: Arc<OnceLock<CancelToken>>,
}

impl UpdateArtifactFetcher for ObservedTransport {
    fn fetch(&self, _: &str, _: u64) -> Result<Vec<u8>, UpdateFailure> {
        panic!("executor must forward cancellation");
    }

    fn fetch_cancellable(
        &self,
        url: &str,
        size: u64,
        shutdown: &CancelToken,
    ) -> Result<Vec<u8>, UpdateFailure> {
        self.shutdown.get_or_init(|| shutdown.clone());
        self.inner.fetch_cancellable(url, size, shutdown)
    }
}

struct Supervisor(PathBuf);

impl RestartRequester for Supervisor {
    fn request_restart(&self, plan: &RestartPlan) -> Result<RestartOutcome, UpdateFailure> {
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "loopback::signed_https_release_and_private_handoff",
                "--nocapture",
            ])
            .env_clear()
            .env("P3_09_TEST_HANDOFF", serde_json::to_string(plan).unwrap())
            .current_dir(&self.0)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(75), "{output:?}");
        Ok(RestartOutcome::HandedOff)
    }
}

fn handoff_helper(input: &str) -> ! {
    let plan: RestartPlan = serde_json::from_str(input).unwrap();
    let root = std::env::current_dir().unwrap();
    let pointer = read_current_pointer(&root).unwrap();
    assert_eq!(pointer.release_id, plan.release_id);
    assert_eq!(pointer.version, plan.installed_version);
    assert_eq!(pointer.commit, plan.expected_commit);
    let receipt = root.join(format!("restart-{}", &pointer.manifest_hash[7..]));
    assert_eq!(fs::read_to_string(receipt).unwrap(), plan.job_id);
    let RestartOutcome::ExitForRestart { exit_code } = ExitForRestartRequester::default()
        .request_restart(&plan)
        .unwrap()
    else {
        panic!("missing exit request");
    };
    // Only the disposable test helper exits. Never execute downloaded bytes.
    std::process::exit(exit_code);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case {
    Valid,
    Temporary503,
    Persistent503,
    GatewayErrors,
    HeaderTimeout,
    CancelPartial,
    ContentRange,
    Chunked,
    LocalCap,
    InternalError,
    Encoded,
    InvalidLength,
    WorkerTamper,
    RendererTamper,
    DependencyTamper,
    Redirect,
    Short,
    Untrusted,
    WrongSan,
}

impl Case {
    fn expected_requests(self) -> &'static [&'static str] {
        match self {
            Self::LocalCap => &[],
            Self::HeaderTimeout => &[
                "worker",
                "worker",
                "static-html",
                "playwright-web",
                "blazor-static",
                "runtime-deps",
            ],
            Self::Temporary503 => &[
                "worker",
                "static-html",
                "playwright-web",
                "blazor-static",
                "runtime-deps",
                "runtime-deps",
            ],
            Self::Persistent503 | Self::GatewayErrors => &["worker"; 3],
            Self::Valid | Self::DependencyTamper => &[
                "worker",
                "static-html",
                "playwright-web",
                "blazor-static",
                "runtime-deps",
            ],
            Self::WrongSan | Self::Untrusted => &["tls rejected"],
            Self::RendererTamper | Self::CancelPartial => &["worker", "static-html"],
            Self::WorkerTamper
            | Self::Redirect
            | Self::Encoded
            | Self::ContentRange
            | Self::Chunked
            | Self::InvalidLength
            | Self::InternalError
            | Self::Short => &["worker"],
        }
    }
}

async fn serve(
    listener: TcpListener,
    acceptor: tokio_rustls::TlsAcceptor,
    artifacts: BTreeMap<String, Vec<u8>>,
    case: Case,
    shutdown: Arc<OnceLock<CancelToken>>,
    mut done: tokio::sync::oneshot::Receiver<()>,
) -> Vec<String> {
    let mut paths = Vec::new();
    let mut stalled = None;
    let mut retry = None::<(Instant, Duration)>;
    let host = format!("\r\nhost: {}\r\n", listener.local_addr().unwrap());
    loop {
        let (socket, _) = tokio::select! {
            _ = &mut done => break,
            incoming = listener.accept() => incoming.unwrap(),
        };
        let Ok(mut stream) = acceptor.accept(socket).await else {
            assert!(matches!(case, Case::Untrusted | Case::WrongSan));
            paths.push("tls rejected".into());
            continue;
        };
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            assert!(request.len() < 4096);
            request.push(stream.read_u8().await.unwrap());
        }
        let request = String::from_utf8(request).unwrap().to_ascii_lowercase();
        assert!(request.contains(&host));
        if let Some((start, minimum)) = retry.take() {
            assert!(start.elapsed() >= minimum, "early retry: {case:?}");
        }
        assert!(request.contains("\r\naccept-encoding: identity\r\n"));
        for forbidden in ["authorization:", "cookie:", "referer:"] {
            assert!(!request.contains(forbidden));
        }
        let name = request
            .lines()
            .next()
            .unwrap()
            .strip_prefix("get /release/")
            .unwrap()
            .strip_suffix(".bin http/1.1")
            .unwrap();
        paths.push(name.to_owned());
        if case == Case::HeaderTimeout && paths.len() == 1 {
            // Keep TLS open without sending any headers. The real transport
            // owns a separate runtime, so use its actual 30s deadline.
            stalled = Some(stream);
            retry = Some((Instant::now(), Duration::from_secs(30)));
            continue;
        }
        drop(stalled.take());
        let body = &artifacts[name];
        if case == Case::CancelPartial && name == "static-html" {
            let len = body.len();
            let partial = format!("HTTP/1.1 200 OK\r\nContent-Length: {len}\r\n\r\nx");
            stream.write_all(partial.as_bytes()).await.unwrap();
            stream.flush().await.unwrap();
            shutdown.get().unwrap().cancel();
            // Hold the unfinished response open until cancellation has returned.
            tokio::time::timeout(Duration::from_secs(5), &mut done)
                .await
                .unwrap()
                .unwrap();
            break;
        }
        let reply = response(case, name, paths.len(), body.clone());
        if matches!(case, Case::GatewayErrors | Case::Persistent503) && paths.len() < 3 {
            let delay = if paths.len() == 1 { 250 } else { 500 };
            retry = Some((Instant::now(), Duration::from_millis(delay)));
        }
        stream.write_all(&reply).await.unwrap();
        let _ = stream.shutdown().await;
    }
    paths
}

fn response(case: Case, name: &str, request_number: usize, mut body: Vec<u8>) -> Vec<u8> {
    let mut len = body.len();
    if case == Case::Chunked {
        let mut reply = format!("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{len:x}\r\n")
            .into_bytes();
        reply.extend(body);
        reply.extend(b"\r\n0\r\n\r\n");
        return reply;
    }
    let status = match (case, name) {
        (Case::Temporary503, "runtime-deps") if request_number == 5 => "503 Service Unavailable",
        (Case::Persistent503, _) => "503 Service Unavailable",
        (Case::GatewayErrors, _) if request_number == 1 => "502 Bad Gateway",
        (Case::GatewayErrors, _) => "504 Gateway Timeout",
        (Case::InternalError, _) => "500 Internal Server Error",
        (Case::Encoded, _) => "200 OK\r\nContent-Encoding: gzip",
        (Case::ContentRange, _) => "200 OK\r\nContent-Range: bytes 0-20/42",
        (Case::InvalidLength, _) => {
            body.push(0);
            len += 1;
            "200 OK"
        }
        (Case::Redirect, _) => "307 Temporary Redirect\r\nLocation: /release/secret.bin",
        (Case::WorkerTamper, "worker")
        | (Case::RendererTamper, "static-html")
        | (Case::DependencyTamper, "runtime-deps") => {
            body[0] ^= 1;
            "200 OK"
        }
        (Case::Short, _) => {
            body.pop();
            "200 OK"
        }
        _ => "200 OK",
    };
    let mut reply =
        format!("HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {len}\r\n\r\n")
            .into_bytes();
    reply.extend(body);
    reply
}

#[tokio::test]
async fn cancellation_during_https_renderer_download_discards_staging() {
    exercise(Case::CancelPartial, Some("update_cancelled")).await;
}

#[test]
fn approval_counts_all_signed_components_against_the_release_limit() {
    let pair = key();
    let mut dispatch = fixture_bundle(
        TARGET_VERSION,
        EXPECTED_COMMIT,
        wire_ts(1_800_000_000),
        wire_ts(1_800_000_600),
        BTreeMap::new(),
    )
    .dispatch;
    let pin = sign(&mut dispatch, &pair);
    let approval = Approval::load(&keys(&pair), |name| match name {
        MANIFEST_PIN_ENV | RESTART_APPROVAL_ENV => Some(pin.clone()),
        RELEASE_BASE_ENV => Some(super::BASE.into()),
        _ => None,
    })
    .unwrap();
    // Exercise the transport's preflight in isolation, without allocating a GiB.
    let manifest = &mut dispatch.signed_manifest.manifest;
    let dependency = manifest.dependencies[0].clone();
    manifest.dependencies.resize(64, dependency.clone());
    let other_bytes =
        manifest.renderers.iter().map(|r| r.size_bytes).sum::<u64>() + 64 * dependency.size_bytes;
    manifest.worker.size_bytes = policy::MAX_ALLOWED_ARTIFACT_BYTES - other_bytes;
    assert!(approval.allows(manifest));
    manifest.dependencies[63].size_bytes += 1;
    assert!(!approval.allows(manifest));
    manifest.worker.size_bytes = 1;
    assert!(approval.allows(manifest));
    manifest.dependencies.push(dependency);
    assert!(!approval.allows(manifest));
}

#[tokio::test]
async fn timeout_before_https_headers_retries_only_the_worker() {
    tokio::time::timeout(Duration::from_secs(45), exercise(Case::HeaderTimeout, None))
        .await
        .unwrap();
}

#[tokio::test]
async fn temporary_503_retries_only_the_failed_dependency() {
    exercise(Case::Temporary503, None).await;
}

#[tokio::test]
async fn persistent_503_stops_after_three_requests_without_handoff() {
    exercise(Case::Persistent503, Some("artifact_fetch_failed")).await;
}

#[tokio::test]
async fn signed_https_release_and_private_handoff() {
    if let Ok(input) = std::env::var("P3_09_TEST_HANDOFF") {
        handoff_helper(&input);
    }
    for (case, error) in [
        (Case::Valid, None),
        (Case::WorkerTamper, Some("hash_mismatch")),
        (Case::RendererTamper, Some("renderer_bundle_mismatch")),
        (Case::DependencyTamper, Some("renderer_bundle_mismatch")),
        (Case::Redirect, Some("artifact_fetch_failed")),
        (Case::GatewayErrors, Some("artifact_fetch_failed")),
        (Case::InternalError, Some("artifact_fetch_failed")),
        (Case::Encoded, Some("artifact_fetch_failed")),
        (Case::ContentRange, Some("artifact_fetch_failed")),
        (Case::Chunked, Some("artifact_fetch_failed")),
        (Case::LocalCap, Some("artifact_too_large")),
        (Case::InvalidLength, Some("artifact_fetch_failed")),
        (Case::Short, Some("artifact_fetch_failed")),
        (Case::Untrusted, Some("artifact_fetch_failed")),
        (Case::WrongSan, Some("artifact_fetch_failed")),
    ] {
        exercise(case, error).await;
    }
}

async fn exercise(case: Case, error: Option<&str>) {
    let env = TestEnv::new();
    let root = env.data_dir.join("updates");
    let (old, binary) = seed_old_release(&root);
    let before = fs::read(root.join("current")).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("https://{}/release/", listener.local_addr().unwrap());
    let bundle = fixture_bundle(
        TARGET_VERSION,
        EXPECTED_COMMIT,
        wire_ts(1_800_000_000),
        wire_ts(1_800_000_600),
        BTreeMap::new(),
    );
    let mut dispatch = bundle.dispatch;
    let manifest = &mut dispatch.signed_manifest.manifest;
    for url in [
        &mut manifest.worker.artifact_url,
        &mut manifest.dependencies[0].artifact_url,
    ]
    .into_iter()
    .chain(manifest.renderers.iter_mut().map(|r| &mut r.artifact_url))
    {
        *url = url.replace(super::BASE, &base);
    }
    let pair = key();
    let pin = sign(&mut dispatch, &pair);
    let lookup = |name: &str| match name {
        MANIFEST_PIN_ENV | RESTART_APPROVAL_ENV => Some(pin.clone()),
        RELEASE_BASE_ENV => Some(base.clone()),
        _ => None,
    };
    let verifier = UpdateVerifierConfig::approved(keys(&pair), lookup).unwrap();
    let mut transport = Approval::load(&keys(&pair), lookup).unwrap();
    assert!(transport.allows(&dispatch.signed_manifest.manifest));
    let (acceptor, cert) = tls::endpoint(case == Case::WrongSan);
    if case != Case::Untrusted {
        transport.test_root = Some(cert);
    }
    let drain = Arc::new(RecordingDrainGate::drained(0));
    let shutdown = Arc::new(OnceLock::new());
    let executor = UpdateExecutor::new(
        &root,
        verifier,
        Arc::new(ObservedTransport {
            inner: transport,
            shutdown: shutdown.clone(),
        }),
        drain.clone(),
        Arc::new(Supervisor(root.clone())),
        if case == Case::LocalCap {
            1
        } else {
            1024 * 1024
        },
    );
    let (stop, done) = tokio::sync::oneshot::channel();
    let server = tokio::spawn(serve(
        listener,
        acceptor,
        bundle.artifacts.clone(),
        case,
        shutdown,
        done,
    ));
    let report =
        tokio::task::spawn_blocking(move || executor.execute(&dispatch, wire_ts(1_800_000_100)))
            .await
            .unwrap();
    let _ = stop.send(());
    let paths = server.await.unwrap();
    assert_eq!(report.error_code(), error, "{case:?}: {report:?}");
    assert_eq!(drain.calls(), 1);
    assert_eq!(paths, case.expected_requests());
    assert_eq!(fs::read(binary).unwrap(), b"old-worker-binary");
    assert_eq!(fs::read_dir(root.join("staging")).unwrap().count(), 0);
    let receipt = root.join(format!("restart-{}", &pin[7..]));
    assert_eq!(receipt.exists(), error.is_none());
    assert_eq!(report.restart_scheduled, error.is_none());
    if error.is_some() {
        assert!(!format!("{report:?}").contains("secret"));
        assert_eq!(fs::read(root.join("current")).unwrap(), before);
        assert_eq!(fs::read_dir(root.join("releases")).unwrap().count(), 1);
    } else {
        assert_eq!(report.previous_release, Some(old));
        let pointer = read_current_pointer(&root).unwrap();
        assert_eq!(pointer.manifest_hash, pin);
        let release = root.join("releases").join(pointer.release_id);
        for (name, bytes) in bundle.artifacts {
            let file = match name.as_str() {
                "worker" => release.join("worker/atrium-worker"),
                "runtime-deps" => release.join("dependencies/runtime-deps/bundle"),
                _ => release.join("renderers").join(name).join("adapter"),
            };
            assert_eq!(fs::read(file).unwrap(), bytes);
        }
    }
}
