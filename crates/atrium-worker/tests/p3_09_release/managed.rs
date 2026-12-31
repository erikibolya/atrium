//! First boot for the server's ignored Linux HTTPS smoke. Only this process
//! trusts the short-lived loopback certificate; subsequent boots use the CLI.

use super::delivery::{Approval, MANIFEST_PIN_ENV, RELEASE_BASE_ENV, RESTART_APPROVAL_ENV};
use super::tls;
use atrium_contracts::updates::UpdateManifest;
use atrium_worker::config::WorkerConfig;
use atrium_worker::runtime::{RuntimeError, UnavailableExecutorHandler, WorkerRuntime};
use atrium_worker::update::policy::UPDATE_TRUSTED_KEYS_ENV;
use atrium_worker::update::{
    ExitForRestartRequester, ImmediateDrainGate, UpdateVerifierConfig, WorkerUpdateBridge,
    WorkerUpdateConfig,
};
use std::{env, fs, io, sync::Arc};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

async fn serve(listener: TcpListener, tls: tokio_rustls::TlsAcceptor) {
    let host = listener.local_addr().unwrap();
    let worker = fs::read(env::var_os("P309_REPLACEMENT").unwrap()).unwrap();
    for (index, name) in [
        "worker",
        "static-html",
        "playwright-web",
        "blazor-static",
        "deps",
        "deps",
    ]
    .into_iter()
    .enumerate()
    {
        let (socket, peer) = listener.accept().await.unwrap();
        assert!(peer.ip().is_loopback());
        let mut stream = tls.accept(socket).await.unwrap();
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            assert!(request.len() < 4096);
            request.push(stream.read_u8().await.unwrap());
        }
        let path = format!("/release/{name}.bin");
        let request = std::str::from_utf8(&request).unwrap();
        assert!(request.starts_with(&format!("GET {path} HTTP/1.1\r\n")));
        let headers = request.to_ascii_lowercase();
        assert!(headers.contains(&format!("\r\nhost: {host}\r\n")));
        assert!(headers.contains("\r\naccept-encoding: identity\r\n"));
        for header in headers.lines().skip(1).filter(|line| !line.is_empty()) {
            assert!(matches!(
                header.split_once(": ").unwrap().0,
                "host" | "accept" | "accept-encoding"
            ));
        }
        let evidence = format!("https://{host}{path}");
        let (status, body): (_, &[u8]) = match index {
            0 => ("200 OK", &worker),
            4 => ("503 Service Unavailable", &[]),
            _ => ("200 OK", evidence.as_bytes()),
        };
        let len = body.len();
        let reply =
            format!("HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {len}\r\n\r\n");
        stream.write_all(reply.as_bytes()).await.unwrap();
        stream.write_all(body).await.unwrap();
        stream.flush().await.unwrap();
        let _ = stream.shutdown().await;
    }
}

#[tokio::test]
#[ignore = "child of managed_https_registration; requires isolated pipes and worker environment"]
async fn deliver() {
    assert_eq!(env::var("P309_CHILD").unwrap(), "https");
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    println!("\nP309_PORT={}", addr.port());
    io::Write::flush(&mut io::stdout()).unwrap();
    let (job, keys, pin, manifest): (String, String, String, UpdateManifest) =
        serde_json::from_reader(io::stdin().lock()).unwrap();
    let lookup = |key: &str| match key {
        UPDATE_TRUSTED_KEYS_ENV => Some(keys.clone()),
        MANIFEST_PIN_ENV | RESTART_APPROVAL_ENV => Some(pin.clone()),
        RELEASE_BASE_ENV => Some(format!("https://{addr}/release/")),
        _ => env::var(key).ok(),
    };
    let worker = WorkerConfig::from_env().unwrap();
    let config =
        WorkerUpdateConfig::from_lookup(worker.data_dir(), worker.tmp_root(), lookup).unwrap();
    let verifier = UpdateVerifierConfig::approved(config.trusted_keys.clone(), lookup)
        .unwrap()
        .for_managed_job(job)
        .unwrap();
    let mut transport = Approval::load(&config.trusted_keys, lookup).unwrap();
    assert!(transport.allows(&manifest));
    let (tls, cert) = tls::endpoint(false);
    transport.test_root = Some(cert);
    let server = tokio::spawn(serve(listener, tls));
    let bridge = WorkerUpdateBridge::with_verifier(
        config,
        verifier,
        Arc::new(transport),
        Arc::new(ImmediateDrainGate),
        Arc::new(ExitForRestartRequester::default()),
    );
    bridge.executor().launch_managed(false).unwrap();
    let result = WorkerRuntime::new(worker, Arc::new(UnavailableExecutorHandler))
        .unwrap()
        .with_updates(Arc::new(bridge))
        .run()
        .await;
    let Err(RuntimeError::RestartRequired { exit_code }) = result else {
        panic!("no restart request");
    };
    server.await.unwrap();
    std::process::exit(exit_code);
}
