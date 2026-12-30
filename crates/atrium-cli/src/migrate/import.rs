use std::collections::BTreeSet;
use std::fs::File;
use std::io::{Seek, Write};
use std::path::{Path, PathBuf};

use atrium_contracts::migration::import::ImportReport;
use reqwest::{Method, blocking::Body, header::CONTENT_TYPE};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use super::{
    Result, check_tree, client, copy_verified, hash, hex, invalid, io_error, parse, read_bytes,
    regular, request, send,
};
use crate::{CliError, GlobalOptions};

const PLAN: &str = "import-plan.json";
const PAYLOAD: &str = "import-payload.json";
const MANIFEST: &str = "artifact-manifest.json";
// Match the ops import endpoint before opening the private multipart spool.
const JSON_LIMIT: u64 = 8 << 20;
const IDENTITY_LIMIT: usize = 10_000;

#[derive(Deserialize)]
struct Blob {
    sha256: String,
    storage_key: String,
    path: String,
    size_bytes: u64,
}

#[derive(Deserialize)]
struct Envelope {
    schema: String,
    source_system: String,
    source_schema: String,
    source_exported_at: String,
}

#[derive(Deserialize)]
struct Manifest {
    blobs: Vec<Blob>,
    counts: Value,
}

fn flags<'a>(mut args: &[&'a str]) -> Result<(&'a Path, &'static str, Option<&'a str>)> {
    let usage = || {
        CliError::usage(
            "migrate import --bundle DIR [--dry-run | --commit --plan-sha256 sha256:HEX]",
        )
    };
    let (mut dir, mut mode, mut digest) = (None, None, None);
    while !args.is_empty() {
        args = match args {
            ["--bundle", path, rest @ ..]
                if dir.is_none() && !path.is_empty() && !path.starts_with("--") =>
            {
                dir = Some(Path::new(*path));
                rest
            }
            ["--dry-run", rest @ ..] if mode.is_none() => {
                mode = Some("dry_run");
                rest
            }
            ["--commit", rest @ ..] if mode.is_none() => {
                mode = Some("commit");
                rest
            }
            ["--plan-sha256", value, rest @ ..] if digest.is_none() && hex(value).is_ok() => {
                digest = Some(*value);
                rest
            }
            _ => return Err(usage()),
        };
    }
    if mode == Some("commit") && digest.is_none() {
        return Err(usage());
    }
    Ok((dir.ok_or_else(usage)?, mode.unwrap_or("dry_run"), digest))
}

// Only known converter counters may be echoed in the CLI summary.
fn safe_counts(counts: &Value) -> bool {
    counts.as_object().is_some_and(|entries| {
        entries.iter().all(|(key, value)| match key.as_str() {
            "memberships" | "accounts" | "knowledge_documents" => {
                value.as_object().is_some_and(|nested| {
                    nested.iter().all(|(key, n)| {
                        matches!(
                            key.as_str(),
                            "mapped" | "unmapped" | "skipped" | "proposed" | "active"
                        ) && n.is_u64()
                    })
                })
            }
            "projects"
            | "tasks"
            | "goals"
            | "runs"
            | "run_events"
            | "design_studies"
            | "design_variants"
            | "design_decisions"
            | "design_decisions_skipped"
            | "captures"
            | "rounds"
            | "annotations"
            | "artifacts"
            | "artifact_blobs"
            | "artifact_bytes"
            | "warnings" => value.is_u64(),
            _ => false,
        })
    })
}

fn validate(dir: &Path, plan: &Value, payload: &[u8], manifest: &[u8]) -> Result<Vec<Blob>> {
    let outputs = &plan["outputs"];
    if plan["schema"] != "atrium.legacy-import.plan.v1"
        || plan["deterministic"] != true
        || !matches!(
            plan["source_system"].as_str(),
            Some("agentatrium" | "redline")
        )
        || outputs["plan_file"] != PLAN
        || outputs["payload_file"] != PAYLOAD
        || outputs["artifact_manifest_file"] != MANIFEST
        || outputs["payload_sha256"] != hash(payload)
        || outputs["artifact_manifest_sha256"] != hash(manifest)
    {
        return Err(invalid());
    }
    for (bytes, schema) in [
        (payload, "atrium.legacy-import.payload.v1"),
        (manifest, "atrium.legacy-import.artifact-manifest.v1"),
    ] {
        let envelope: Envelope = parse(bytes)?;
        if envelope.schema != schema
            || plan["source_system"] != envelope.source_system
            || plan["source_schema"] != envelope.source_schema
            || plan["source_exported_at"] != envelope.source_exported_at
        {
            return Err(invalid());
        }
    }
    let Manifest { blobs, counts } = parse(manifest)?;
    let mut paths = BTreeSet::from([
        PathBuf::from(PLAN),
        PathBuf::from(PAYLOAD),
        PathBuf::from(MANIFEST),
    ]);
    let mut total = 0u64;
    for blob in &blobs {
        let h = hex(&blob.sha256)?;
        let key = format!("sha256/{}/{}/{h}", &h[..2], &h[2..4]);
        total = total.checked_add(blob.size_bytes).ok_or_else(invalid)?;
        if blob.size_bytes == 0
            || total > super::IMPORT_MEDIA_LIMIT
            || blob.storage_key != key
            || blob.path != format!("artifacts/{key}")
            || !paths.insert(PathBuf::from(&blob.path))
        {
            return Err(invalid());
        }
    }
    if !safe_counts(&plan["counts"]["import"])
        || counts["total_bytes"] != total
        || counts["blobs"] != blobs.len()
        || plan["counts"]["import"]["artifact_bytes"] != total
        || plan["counts"]["import"]["artifact_blobs"] != blobs.len()
    {
        return Err(invalid());
    }
    check_tree(dir, &paths)?;
    Ok(blobs)
}

// Spool exactly the bytes hashed, then send only after all checks pass. The
// private file has no persistent name and is closed on every error path.
fn spool() -> Result<File> {
    let path = std::env::temp_dir().join(format!("atrium-{}", Uuid::now_v7()));
    #[cfg(unix)]
    {
        let file = super::private_file(&path)?;
        std::fs::remove_file(path).map_err(io_error)?;
        Ok(file)
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .share_mode(0)
            .custom_flags(0x0400_0000) // FILE_FLAG_DELETE_ON_CLOSE
            .open(path)
            .map_err(io_error)
    }
}

fn header(file: &mut File, boundary: &str, name: &str, mime: &str) -> Result<()> {
    write!(file, "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\nContent-Type: {mime}\r\n\r\n").map_err(io_error)
}

pub(super) fn upload(options: &GlobalOptions, args: &[&str]) -> Result<Value> {
    let (dir, mode, approved) = flags(args)?;
    let read = |name| read_bytes(regular(&dir.join(name), JSON_LIMIT)?, JSON_LIMIT);
    let plan_bytes = read(PLAN)?;
    let digest = hash(&plan_bytes);
    if approved.is_some_and(|expected| expected != digest) {
        return Err(CliError::config(
            "approved plan SHA-256 does not match bundle",
        ));
    }
    let plan: Value = parse(&plan_bytes)?;
    let identities = plan["id_map"].as_array().ok_or_else(invalid)?.len();
    if identities > IDENTITY_LIMIT {
        return Err(invalid());
    }
    let payload = read(PAYLOAD)?;
    let manifest = read(MANIFEST)?;
    let blobs = validate(dir, &plan, &payload, &manifest)?;
    let api = client(options)?;
    let boundary = format!("atrium-{}", Uuid::now_v7().simple());
    let mut body = spool()?;
    for (name, mime, bytes) in [
        ("mode", "text/plain", mode.as_bytes()),
        ("plan_sha256", "text/plain", digest.as_bytes()),
        (PLAN, "application/json", &plan_bytes),
        (PAYLOAD, "application/json", &payload),
        (MANIFEST, "application/json", &manifest),
    ] {
        header(&mut body, &boundary, name, mime)?;
        body.write_all(bytes).map_err(io_error)?;
        body.write_all(b"\r\n").map_err(io_error)?;
    }
    for blob in blobs {
        let name = format!("blob-{}", hex(&blob.sha256)?);
        header(&mut body, &boundary, &name, "application/octet-stream")?;
        let file = regular(&dir.join(blob.path), blob.size_bytes)?;
        copy_verified(file, &mut body, blob.size_bytes, &blob.sha256)?;
        body.write_all(b"\r\n").map_err(io_error)?;
    }
    write!(body, "--{boundary}--\r\n").map_err(io_error)?;
    let len = body.stream_position().map_err(io_error)?;
    body.rewind().map_err(io_error)?;
    let request = request(&api, Method::POST, "imports")
        .header(
            CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::sized(body, len));
    let report: ImportReport = parse(&read_bytes(send(request)?, 1 << 20)?)?;
    if report.mode != mode
        || report.plan_sha256 != digest
        || report.identities != identities
        || plan["source_system"] != report.source_system
        || report.counts != plan["counts"]["import"]
    {
        return Err(invalid());
    }
    // Omit untrusted free-form strings, including server notices.
    Ok(
        json!({"mode":mode, "plan_sha256":digest, "source_system":report.source_system,
        "counts":report.counts, "replayed":report.replayed, "identities":report.identities}),
    )
}
