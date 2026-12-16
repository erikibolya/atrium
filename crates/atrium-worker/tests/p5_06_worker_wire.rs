//! P5-06 worker proof HTTP wire test: streams a valid multipart proof round upload against a
//! local TCP server and maps success / `lease_lost` responses without leaking tokens.

#![allow(clippy::too_many_lines)]

use std::fs;
use std::sync::{Arc, Mutex};

use atrium_contracts::capture::RoundArtifactKind;
use atrium_contracts::ids::{CommandId, LeaseId, RunId, Sha256Hash};
use atrium_worker::config::SecretToken;
use atrium_worker::proof::{
    HttpProofWire, ProofArtifactUpload, ProofRoundUploadRequest, ProofRoundUploader,
    ProofUploadErrorKind, RetryingProofUploader,
};
use atrium_worker::runtime::Cancellation;
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const PROJECT_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00";
const TASK_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03";
const RUN_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e04";
const WORKER_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e0d";
const COMMAND_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10";
const LEASE_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e11";
const LEASE_TOKEN: &str = "TEST_P506_lease_token_secret";
const WORKER_TOKEN: &str = "atr_agt_TEST_p506_worker_token_0123456789abcdefghij";

fn temp_root(label: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!(
        "atrium-p506-wire-{label}-{}-{:?}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos())
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    root
}

#[tokio::test]
async fn http_proof_wire_streams_valid_multipart_and_maps_responses() {
    let root = temp_root("ok");
    let proof_file = root.join("manifest.json");
    let proof_bytes = br#"{"proof":true}"#;
    fs::write(&proof_file, proof_bytes).unwrap();
    let digest = {
        use sha2::{Digest, Sha256};
        let value = Sha256::digest(proof_bytes);
        let mut hex = String::new();
        for byte in value {
            use std::fmt::Write as _;
            let _ = write!(hex, "{byte:02x}");
        }
        format!("sha256:{hex}")
    };
    let request = ProofRoundUploadRequest {
        run_id: RunId::parse(RUN_ID).unwrap(),
        command_id: CommandId::parse(COMMAND_ID).unwrap(),
        lease_id: LeaseId::parse(LEASE_ID).unwrap(),
        lease_token: LEASE_TOKEN.to_owned(),
        idempotency_key: format!("proof-round-{COMMAND_ID}"),
        summary: Some("Worker proof round".to_owned()),
        annotations: Vec::new(),
        artifacts: vec![ProofArtifactUpload {
            part_name: "artifact_0".to_owned(),
            kind: RoundArtifactKind::Manifest,
            filename: "manifest.json".to_owned(),
            path: proof_file.clone(),
            mime: "application/json".to_owned(),
            sha256: Sha256Hash::parse(&digest).unwrap(),
            size_bytes: proof_bytes.len() as u64,
        }],
    };
    let response_body = json!({
        "round": {
            "schema_version": 1,
            "id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e33",
            "project_id": PROJECT_ID,
            "task_id": TASK_ID,
            "run_id": RUN_ID,
            "capture_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e31",
            "kind": "proof",
            "round_number": 2,
            "previous_round_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e34",
            "created_at": "2026-12-15T12:34:56.789Z",
            "created_by": {"kind": "worker", "id": WORKER_ID},
            "summary": "Worker proof round",
            "artifacts": [{
                "kind": "manifest",
                "artifact_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e32",
                "sha256": digest
            }],
            "status": "submitted",
            "submitted_at": "2026-12-15T12:34:56.789Z"
        },
        "artifacts": [{
            "kind": "manifest",
            "artifact_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e32",
            "sha256": digest,
            "filename": "manifest.json",
            "mime": "application/json",
            "size_bytes": proof_bytes.len(),
            "available": true
        }],
        "annotations": [],
        "proof_is_evidence_only": true,
        "requires_explicit_review_decision": true,
        "automerge_permitted": false
    })
    .to_string();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let expected_body = response_body.clone();
    let captured = Arc::new(Mutex::new(Vec::<u8>::new()));
    let captured_clone = Arc::clone(&captured);
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut buffer = Vec::new();
        let mut temp = [0_u8; 4096];
        let mut header_end = None;
        let mut content_length = 0usize;
        loop {
            let read = stream.read(&mut temp).await.unwrap();
            if read == 0 {
                break;
            }
            buffer.extend_from_slice(&temp[..read]);
            if header_end.is_none()
                && let Some(index) = buffer.windows(4).position(|window| window == b"\r\n\r\n")
            {
                header_end = Some(index + 4);
                let headers = String::from_utf8_lossy(&buffer[..index]).to_ascii_lowercase();
                for line in headers.lines() {
                    if let Some(value) = line.strip_prefix("content-length:") {
                        content_length = value.trim().parse().unwrap_or(0);
                    }
                }
            }
            if let Some(end) = header_end
                && buffer.len() >= end + content_length
            {
                break;
            }
        }
        *captured_clone.lock().unwrap() = buffer;
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            expected_body.len(),
            expected_body
        );
        stream.write_all(response.as_bytes()).await.unwrap();
        stream.flush().await.unwrap();
    });
    let uploader = RetryingProofUploader::new(
        HttpProofWire::from_url_and_token(
            &format!("http://{addr}"),
            SecretToken::new(WORKER_TOKEN),
        )
        .with_timeout(std::time::Duration::from_secs(5)),
        1,
        std::time::Duration::from_millis(1),
    );
    let receipt = uploader
        .upload_proof_round(request.clone(), Cancellation::new())
        .await
        .expect("wire upload succeeds");
    server.await.unwrap();
    assert_eq!(receipt.round_id, "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e33");
    assert_eq!(receipt.round_number, 2);
    assert_eq!(
        receipt.artifact_ids,
        vec!["0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e32"]
    );
    let raw = String::from_utf8_lossy(&captured.lock().unwrap()).into_owned();
    assert!(raw.starts_with(&format!(
        "POST /api/v1/worker/runs/{RUN_ID}/proof-rounds HTTP/1.1"
    )));
    assert!(raw.contains(&format!("Authorization: Bearer {WORKER_TOKEN}")));
    assert!(raw.contains(&format!("Idempotency-Key: proof-round-{COMMAND_ID}")));
    assert!(raw.contains("Content-Type: multipart/form-data; boundary="));
    assert!(raw.contains("name=\"metadata\""));
    assert!(raw.contains("\"schema_version\":1"));
    assert!(raw.contains("name=\"command_id\""));
    assert!(raw.contains(&format!("\r\n\r\n{COMMAND_ID}\r\n")));
    assert!(raw.contains("name=\"lease_id\""));
    assert!(raw.contains("name=\"lease_token\""));
    assert!(raw.contains(&format!("\r\n\r\n{LEASE_TOKEN}\r\n")));
    assert!(raw.contains("name=\"artifact_0\"; filename=\"manifest.json\""));
    assert!(raw.contains("Content-Type: application/json"));
    assert!(raw.contains("{\"proof\":true}"));

    // 409 lease_lost maps to a non-retryable LeaseLost error without leaking tokens/bodies.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut temp = [0_u8; 4096];
        let _ = stream.read(&mut temp).await.unwrap();
        let body = r#"{"error":{"code":"lease_lost","message":"Lease is no longer active."}}"#;
        let response = format!(
            "HTTP/1.1 409 Conflict\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        stream.write_all(response.as_bytes()).await.unwrap();
    });
    let uploader = RetryingProofUploader::new(
        HttpProofWire::from_url_and_token(
            &format!("http://{addr}"),
            SecretToken::new(WORKER_TOKEN),
        )
        .with_timeout(std::time::Duration::from_secs(5)),
        1,
        std::time::Duration::from_millis(1),
    );
    let error = uploader
        .upload_proof_round(request, Cancellation::new())
        .await
        .expect_err("lease lost");
    server.await.unwrap();
    assert_eq!(error.kind, ProofUploadErrorKind::LeaseLost);
    assert!(!error.retryable);
    assert!(!error.message.contains(WORKER_TOKEN));
    assert!(!error.message.contains(LEASE_TOKEN));
    let _ = fs::remove_dir_all(&root);
}
