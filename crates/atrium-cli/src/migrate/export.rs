mod snapshot;

use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use atrium_contracts::migration::export::{ExportManifest, ProjectExport};
use reqwest::Method;
use serde_json::{Value, json};
use uuid::Uuid;

use super::{
    JSON_LIMIT, Result, check_tree, client, copy_verified, directory, hash, hex, invalid, io_error,
    parse, private_file, read_bytes, regular, request, send,
};
use crate::{CliError, GlobalOptions};

const MANIFEST: &str = "manifest.json";
const CHECKSUM: &str = "manifest.sha256";

fn valid_timestamp(text: &str) -> bool {
    let Some(utc) = text.strip_suffix('Z') else {
        return false;
    };
    let (date, fraction) = utc.split_once('.').unwrap_or((utc, "000"));
    !fraction.is_empty()
        && fraction.bytes().all(|b| b.is_ascii_digit())
        && format!("{date}.000Z")
            .parse::<atrium_contracts::Timestamp>()
            .is_ok()
}

fn valid_version(version: &str) -> bool {
    version.starts_with(|c: char| c.is_ascii_digit())
        && version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+'))
}

fn layout(manifest: &ExportManifest) -> Result<BTreeSet<PathBuf>> {
    let mut paths = BTreeSet::from([PathBuf::from(MANIFEST), PathBuf::from(CHECKSUM)]);
    if manifest.schema_version != 1
        || manifest.project_id.is_nil()
        || !valid_version(&manifest.atrium_version)
        || !valid_timestamp(&manifest.generated_at)
        || manifest
            .exclusions
            .iter()
            .any(|text| atrium_core::redaction::redact_text(text) != *text)
        || manifest.files.len() != snapshot::TABLES.len()
        || manifest.counts.len() != manifest.files.len() + 1
        || manifest.counts.get("projects") != Some(&1)
        || manifest.counts.get("artifacts") != Some(&(manifest.artifacts.len() as u64))
        || manifest.artifacts.len() > 1024
    {
        return Err(invalid());
    }
    let mut remaining = 16u64 << 20;
    let mut rows = 100_000u64;
    for file in &manifest.files {
        let stem = file.path.strip_suffix(".jsonl").ok_or_else(invalid)?;
        if !snapshot::TABLES.iter().any(|&(name, _)| name == stem)
            || !paths.insert(PathBuf::from(&file.path))
        {
            return Err(invalid());
        }
        remaining = remaining.checked_sub(file.size_bytes).ok_or_else(invalid)?;
        rows = rows
            .checked_sub(*manifest.counts.get(stem).ok_or_else(invalid)?)
            .ok_or_else(invalid)?;
        hex(&file.sha256)?;
    }
    let mut budget = 512u64 << 20;
    for artifact in &manifest.artifacts {
        budget = budget
            .checked_sub(artifact.size_bytes)
            .ok_or_else(invalid)?;
        if artifact.size_bytes > 25 << 20
            || artifact.mime != "image/png"
            || !matches!(artifact.kind.as_str(), "screenshot" | "capture_media")
            || !paths.insert(blob(artifact.artifact_id))
        {
            return Err(invalid());
        }
        hex(&artifact.sha256)?;
    }
    Ok(paths)
}

fn blob(id: Uuid) -> PathBuf {
    Path::new("artifacts").join(id.to_string())
}

pub(super) fn verify(dir: &Path) -> Result<Value> {
    verify_snapshot(dir, None)
}

fn verify_snapshot(dir: &Path, expected: Option<&[u8]>) -> Result<Value> {
    let data = read_bytes(regular(&dir.join(MANIFEST), JSON_LIMIT)?, JSON_LIMIT)?;
    if expected.is_some_and(|bytes| bytes != data) {
        return Err(invalid());
    }
    let digest = hash(&data);
    if read_bytes(regular(&dir.join(CHECKSUM), 72)?, 72)? != format!("{digest}\n").as_bytes() {
        return Err(invalid());
    }
    snapshot::check_counts(&data)?;
    let manifest: ExportManifest = parse(&data)?;
    let paths = layout(&manifest)?;
    check_tree(dir, &paths)?;
    let before = stamps(dir, &paths)?;
    let mut snapshot = snapshot::Snapshot::default();
    for &(table, columns) in snapshot::TABLES {
        let path = format!("{table}.jsonl");
        let file = manifest
            .files
            .iter()
            .find(|f| f.path == path)
            .ok_or_else(invalid)?;
        let data = read_bytes(
            regular(&dir.join(&file.path), file.size_bytes)?,
            file.size_bytes,
        )?;
        if data.len() as u64 != file.size_bytes || hash(&data) != file.sha256 {
            return Err(invalid());
        }
        snapshot.table(&manifest, table, columns, &data)?;
    }
    for artifact in &manifest.artifacts {
        let file = regular(&dir.join(blob(artifact.artifact_id)), artifact.size_bytes)?;
        let bytes = read_bytes(file, artifact.size_bytes)?;
        if bytes.len() as u64 != artifact.size_bytes || hash(&bytes) != artifact.sha256 {
            return Err(invalid());
        }
        snapshot.media(artifact, &bytes)?;
    }
    check_tree(dir, &paths)?;
    if read_bytes(regular(&dir.join(MANIFEST), JSON_LIMIT)?, JSON_LIMIT)? != data
        || read_bytes(regular(&dir.join(CHECKSUM), 72)?, 72)? != format!("{digest}\n").as_bytes()
        || before != stamps(dir, &paths)?
    {
        return Err(invalid());
    }
    let metadata_only = manifest.counts["artifact_refs"]
        .checked_sub(manifest.counts["artifacts"])
        .ok_or_else(invalid)?;
    Ok(json!({
        "verified":true, "project_id":manifest.project_id, "manifest_sha256":digest,
        "counts":manifest.counts, "metadata_only_artifacts":metadata_only
    }))
}

// Detect edits and replacements while hashing the other files. The caller
// must still control the parent directory through publication.
#[derive(PartialEq)]
struct Stamp {
    len: u64,
    modified: std::time::SystemTime,
    #[cfg(unix)]
    identity: (u64, u64, i64, i64),
}

fn stamps(dir: &Path, paths: &BTreeSet<PathBuf>) -> Result<Vec<Stamp>> {
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt;
    paths
        .iter()
        .map(|path| {
            let m = fs::symlink_metadata(dir.join(path)).map_err(io_error)?;
            Ok(Stamp {
                len: m.len(),
                modified: m.modified().map_err(io_error)?,
                #[cfg(unix)]
                identity: (m.dev(), m.ino(), m.ctime(), m.ctime_nsec()),
            })
        })
        .collect()
}

fn mkdir(path: &Path) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path).map_err(io_error)
}

fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    private_file(path)?.write_all(bytes).map_err(io_error)
}

fn vacant(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        _ => Err(CliError::config(
            "export destination must be a new directory",
        )),
    }
}

fn publish(stage: &Path, dest: &Path) -> Result<()> {
    vacant(dest)?;
    // POSIX rename can clobber an empty directory created between check and
    // rename. Use coreutils' no-replace rename for siblings on Linux.
    #[cfg(target_os = "linux")]
    {
        use std::process::{Command, Stdio};
        let status = Command::new("/usr/bin/mv")
            .env_clear()
            .args(["-nT", "--"])
            .arg(stage)
            .arg(dest)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(io_error)?;
        if !status.success() || stage.try_exists().map_err(io_error)? {
            return Err(CliError::config(
                "could not publish export without overwriting destination",
            ));
        }
        Ok(())
    }
    #[cfg(not(target_os = "linux"))]
    fs::rename(stage, dest).map_err(io_error)
}

pub(super) fn download(options: &GlobalOptions, project: Uuid, dest: &Path) -> Result<Value> {
    let parent = dest.parent().ok_or_else(invalid)?;
    directory(parent)?;
    vacant(dest)?;
    let api = client(options)?;
    let route = format!("exports/projects/{project}");
    let response = send(request(&api, Method::GET, &route))?;
    let response = read_bytes(response, JSON_LIMIT)?;
    snapshot::check_maps(&response)?;
    let export: ProjectExport = parse(&response)?;
    drop(response);
    let manifest = &export.manifest;
    layout(manifest)?;
    if manifest.project_id != project || manifest.files.len() != export.files.len() {
        return Err(invalid());
    }
    let stage = parent.join(format!(".atrium-{}", Uuid::now_v7()));
    mkdir(&stage)?;
    let result = (|| {
        mkdir(&stage.join("artifacts"))?;
        let bytes = serde_json::to_vec_pretty(manifest).map_err(|_| invalid())?;
        write(&stage.join(MANIFEST), &bytes)?;
        write(
            &stage.join(CHECKSUM),
            format!("{}\n", hash(&bytes)).as_bytes(),
        )?;
        for file in &manifest.files {
            let data = export.files.get(&file.path).ok_or_else(invalid)?;
            if data.len() as u64 != file.size_bytes || hash(data.as_bytes()) != file.sha256 {
                return Err(invalid());
            }
            write(&stage.join(&file.path), data.as_bytes())?;
        }
        for artifact in &manifest.artifacts {
            let url = format!("{route}/artifacts/{}", artifact.artifact_id);
            let response = send(request(&api, Method::GET, &url))?;
            let mut file = private_file(&stage.join(blob(artifact.artifact_id)))?;
            copy_verified(response, &mut file, artifact.size_bytes, &artifact.sha256)?;
        }
        let report = verify_snapshot(&stage, Some(&bytes))?;
        publish(&stage, dest)?;
        Ok(report)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(stage);
    }
    result
}
