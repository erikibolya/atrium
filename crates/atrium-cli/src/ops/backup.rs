//! Backup create/verify/restore-drill implementation for `atrium-cli ops backup` (P7-03).
//!
//! Safety rules:
//! - database URLs are read only from environment variables named via `--database-url-env` /
//!   `--admin-database-url-env`; any `--database-url` argument is rejected before parsing;
//! - manifests contain counts, relative simple file names and content hashes only (no host paths
//!   or credentials); backup directories are created with owner-only permissions where supported;
//! - restore drills always create a disposable `atrium_restore_drill_<uuid>` database and a temp
//!   artifact root, verify counts/hashes/digest, and drop/clean both even on failure;
//! - output and error messages never include DB passwords or raw SQL errors.

use std::collections::BTreeSet;
use std::env;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use atrium_contracts::Validate as _;
use atrium_contracts::ids::Sha256Hash;
use atrium_contracts::ops_actions::{
    OPS_BACKUP_ARTIFACTS_DIR, OPS_BACKUP_DUMP_FILE_NAME, OPS_BACKUP_FORMAT_VERSION,
    OPS_BACKUP_MANIFEST_FILE_NAME, OpsBackupArtifactCheck, OpsBackupArtifactEntry,
    OpsBackupCreateResult, OpsBackupDatabaseCheck, OpsBackupDatabaseSummary, OpsBackupFileCheck,
    OpsBackupFileEntry, OpsBackupManifest, OpsBackupVerifyResult, OpsRestoreDrillResult,
};
use atrium_contracts::time::Timestamp;
use atrium_server::artifacts::{
    ArtifactConfig, ArtifactStore, DEFAULT_ARTIFACT_MAX_BYTES, verify_backup,
};
use atrium_server::ops_actions::{load_backup_database_summary, verification_view};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use time::OffsetDateTime;
use url::Url;
use uuid::Uuid;

use crate::CliError;

const EXIT_VERIFY_FAILED: u8 = 6;
const EXIT_TOOL_BLOCKED: u8 = 7;
const MAX_CAPTURED_ERROR_CHARS: usize = 500;
const DATABASE_URL_ENV_DEFAULT: &str = "DATABASE_URL";
const ARTIFACT_ROOT_ENV: &str = "ATRIUM_ARTIFACT_ROOT";

fn verify_failed(message: impl Into<String>) -> CliError {
    CliError {
        code: EXIT_VERIFY_FAILED,
        message: message.into(),
    }
}

fn tool_blocked(message: impl Into<String>) -> CliError {
    CliError {
        code: EXIT_TOOL_BLOCKED,
        message: message.into(),
    }
}

fn now_timestamp() -> Result<Timestamp, CliError> {
    let now = OffsetDateTime::now_utc();
    let millis = i64::try_from(now.unix_timestamp_nanos() / 1_000_000)
        .map_err(|_| CliError::config("failed to build timestamp"))?;
    Timestamp::from_unix_millis(millis).map_err(|_| CliError::config("failed to build timestamp"))
}

fn sha256_hash(hex: &str) -> Result<Sha256Hash, CliError> {
    Sha256Hash::parse(&format!("sha256:{hex}"))
        .map_err(|_| CliError::config("failed to encode content hash"))
}

fn hex(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(output, "{byte:02x}");
    }
    output
}

fn sha256_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex(&hasher.finalize())
}

fn sha256_file(path: &Path) -> Result<(String, u64), CliError> {
    let mut file = File::open(path).map_err(|error| {
        CliError::config(format!("failed to open backup file: {}", error.kind()))
    })?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 64 * 1024];
    let mut total = 0_u64;
    loop {
        let read = file.read(&mut buffer).map_err(|error| {
            CliError::config(format!("failed to read backup file: {}", error.kind()))
        })?;
        if read == 0 {
            break;
        }
        total = total.saturating_add(u64::try_from(read).unwrap_or(0));
        hasher.update(&buffer[..read]);
    }
    Ok((hex(&hasher.finalize()), total))
}

fn copy_file_with_hash(source: &Path, destination: &Path) -> Result<(String, u64), CliError> {
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            CliError::config(format!(
                "failed to create backup directory: {}",
                error.kind()
            ))
        })?;
    }
    let mut input = File::open(source).map_err(|error| {
        CliError::config(format!("failed to open source blob: {}", error.kind()))
    })?;
    let mut output = File::create(destination).map_err(|error| {
        CliError::config(format!("failed to create backup file: {}", error.kind()))
    })?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 64 * 1024];
    let mut total = 0_u64;
    loop {
        let read = input.read(&mut buffer).map_err(|error| {
            CliError::config(format!("failed to read source blob: {}", error.kind()))
        })?;
        if read == 0 {
            break;
        }
        output.write_all(&buffer[..read]).map_err(|error| {
            CliError::config(format!("failed to write backup file: {}", error.kind()))
        })?;
        hasher.update(&buffer[..read]);
        total = total.saturating_add(u64::try_from(read).unwrap_or(0));
    }
    output.flush().map_err(|error| {
        CliError::config(format!("failed to flush backup file: {}", error.kind()))
    })?;
    restrict_file_permissions(destination);
    Ok((hex(&hasher.finalize()), total))
}

fn restrict_dir_permissions(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
    }
    #[cfg(not(unix))]
    let _ = path;
}

fn restrict_file_permissions(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = path;
}

fn parse_flag_value(args: &[String], index: &mut usize, flag: &str) -> Result<String, CliError> {
    let value = args
        .get(*index + 1)
        .ok_or_else(|| CliError::usage(format!("{flag} requires a value")))?;
    *index += 2;
    Ok(value.clone())
}

fn reject_secret_argv(args: &[String]) -> Result<(), CliError> {
    for arg in args {
        if arg == "--database-url"
            || arg.starts_with("--database-url=")
            || arg == "--admin-database-url"
            || arg.starts_with("--admin-database-url=")
            || arg == "--password"
            || arg.starts_with("--password=")
        {
            return Err(CliError::usage(
                "secrets are never accepted on the command line; use --database-url-env VAR / \
                 --admin-database-url-env VAR and environment variables",
            ));
        }
    }
    Ok(())
}

fn read_env_secret(env_name: &str) -> Result<String, CliError> {
    if env_name.is_empty()
        || !env_name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        return Err(CliError::usage(
            "environment variable name must contain only letters, digits and underscores",
        ));
    }
    let value = env::var(env_name)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            CliError::config(format!(
                "database URL environment variable {env_name} is not set (never pass DB \
                 credentials in argv)"
            ))
        })?;
    Ok(value)
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let high = (bytes[index + 1] as char).to_digit(16);
            let low = (bytes[index + 2] as char).to_digit(16);
            if let (Some(high), Some(low)) = (high, low) {
                output.push(u8::try_from(high * 16 + low).unwrap_or(0));
                index += 3;
                continue;
            }
        }
        output.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&output).into_owned()
}

struct PgConnectionParts {
    host: String,
    port: u16,
    user: String,
    password: Option<String>,
    database: String,
    sslmode: Option<String>,
}

fn parse_pg_url(raw: &str) -> Result<PgConnectionParts, CliError> {
    let url = Url::parse(raw).map_err(|_| CliError::config("database URL is invalid"))?;
    if !matches!(url.scheme(), "postgres" | "postgresql") {
        return Err(CliError::config(
            "database URL must use postgres:// or postgresql://",
        ));
    }
    let host = url
        .host_str()
        .filter(|host| !host.is_empty())
        .ok_or_else(|| CliError::config("database URL is missing a host"))?
        .to_owned();
    let port = url.port().unwrap_or(5432);
    let user = percent_decode(url.username());
    let password = url.password().map(percent_decode);
    let database = percent_decode(url.path().trim_start_matches('/'));
    let sslmode = url
        .query_pairs()
        .find(|(key, _)| key == "sslmode")
        .map(|(_, value)| value.into_owned());
    Ok(PgConnectionParts {
        host,
        port,
        user,
        password,
        database,
        sslmode,
    })
}

fn with_url_database(raw: &str, database: &str) -> Result<String, CliError> {
    let mut url = Url::parse(raw).map_err(|_| CliError::config("database URL is invalid"))?;
    url.set_path(&format!("/{database}"));
    Ok(url.to_string())
}

fn apply_pg_env(command: &mut Command, parts: &PgConnectionParts, database_override: Option<&str>) {
    command.env_clear();
    for key in [
        "PATH",
        "PATHEXT",
        "SystemRoot",
        "SYSTEMROOT",
        "TEMP",
        "TMP",
        "HOME",
        "LD_LIBRARY_PATH",
    ] {
        if let Ok(value) = env::var(key) {
            command.env(key, value);
        }
    }
    command.env("PGHOST", &parts.host);
    command.env("PGPORT", parts.port.to_string());
    if !parts.user.is_empty() {
        command.env("PGUSER", &parts.user);
    }
    if let Some(password) = &parts.password {
        command.env("PGPASSWORD", password);
    }
    let database = database_override.unwrap_or(&parts.database);
    if !database.is_empty() {
        command.env("PGDATABASE", database);
    }
    if let Some(sslmode) = &parts.sslmode {
        command.env("PGSSLMODE", sslmode);
    }
    command.env("PGAPPNAME", "atrium-cli-backup");
}

fn redact_stderr(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    let redacted = crate::redact(text.trim());
    redacted.chars().take(MAX_CAPTURED_ERROR_CHARS).collect()
}

fn now_pool_url_connect(runtime: &tokio::runtime::Runtime, url: &str) -> Result<PgPool, CliError> {
    runtime
        .block_on(async {
            atrium_server::db::pool::connect_with(url, 4, Duration::from_secs(10)).await
        })
        .map_err(|_| CliError::config("database connection failed"))
}

fn connect_env(runtime: &tokio::runtime::Runtime, raw_url: &str) -> Result<PgPool, CliError> {
    parse_pg_url(raw_url)?;
    now_pool_url_connect(runtime, raw_url)
}

fn write_json_output(
    json_output: bool,
    value: &serde_json::Value,
    human: &str,
) -> Result<(), CliError> {
    if json_output {
        let text = serde_json::to_string_pretty(value)
            .map_err(|_| CliError::config("json encode failed"))?;
        println!("{text}");
    } else {
        println!("{human}");
    }
    Ok(())
}

fn backup_artifact_root(backup_dir: &Path) -> PathBuf {
    backup_dir.join(OPS_BACKUP_ARTIFACTS_DIR)
}

fn manifest_path(backup_dir: &Path) -> PathBuf {
    backup_dir.join(OPS_BACKUP_MANIFEST_FILE_NAME)
}

fn read_manifest(backup_dir: &Path) -> Result<OpsBackupManifest, CliError> {
    let path = manifest_path(backup_dir);
    let metadata =
        fs::symlink_metadata(&path).map_err(|_| verify_failed("backup manifest is missing"))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(verify_failed("backup manifest is not a regular file"));
    }
    let bytes = fs::read(&path).map_err(|_| verify_failed("backup manifest is unreadable"))?;
    let manifest: OpsBackupManifest =
        serde_json::from_slice(&bytes).map_err(|_| verify_failed("backup manifest is invalid"))?;
    manifest
        .validate()
        .map_err(|_| verify_failed("backup manifest failed validation"))?;
    Ok(manifest)
}

fn validate_backup_files(
    backup_dir: &Path,
    manifest: &OpsBackupManifest,
) -> (OpsBackupFileCheck, Vec<String>) {
    let mut issues = Vec::new();
    let dump_path = backup_dir.join(&manifest.dump.file);
    let mut check = OpsBackupFileCheck::default();
    match fs::symlink_metadata(&dump_path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
            issues.push("dump_unsafe".to_owned());
        }
        Ok(metadata) => {
            check.present = true;
            if metadata.len() == manifest.dump.size_bytes {
                check.size_ok = true;
            } else {
                issues.push("dump_size_mismatch".to_owned());
            }
            match sha256_file(&dump_path) {
                Ok((hash, _)) if hash == manifest.dump.sha256.hex() => {
                    check.sha256_ok = true;
                }
                Ok(_) => issues.push("dump_sha256_mismatch".to_owned()),
                Err(_) => issues.push("dump_unreadable".to_owned()),
            }
        }
        Err(_) => issues.push("dump_missing".to_owned()),
    }
    (check, issues)
}

fn walk_regular_files(
    root: &Path,
    prefix: &Path,
    files: &mut Vec<(String, PathBuf)>,
    unsafe_count: &mut u64,
) -> Result<(), CliError> {
    let Ok(entries) = fs::read_dir(root) else {
        return Ok(());
    };
    for entry in entries {
        let entry = entry.map_err(|error| {
            CliError::config(format!("failed to scan backup artifacts: {}", error.kind()))
        })?;
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path).map_err(|error| {
            CliError::config(format!(
                "failed to inspect backup artifact: {}",
                error.kind()
            ))
        })?;
        if metadata.file_type().is_symlink() {
            *unsafe_count = unsafe_count.saturating_add(1);
            continue;
        }
        if metadata.is_dir() {
            walk_regular_files(&path, prefix, files, unsafe_count)?;
        } else if metadata.is_file() {
            if let Ok(relative) = path.strip_prefix(prefix) {
                let key = relative
                    .components()
                    .map(|component| component.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                files.push((key, path));
            }
        } else {
            *unsafe_count = unsafe_count.saturating_add(1);
        }
    }
    Ok(())
}

fn validate_backup_artifacts(
    backup_dir: &Path,
    manifest: &OpsBackupManifest,
) -> (OpsBackupArtifactCheck, Vec<String>) {
    let mut issues = Vec::new();
    let mut check = OpsBackupArtifactCheck {
        expected: u64::try_from(manifest.artifacts.len()).unwrap_or(0),
        ..OpsBackupArtifactCheck::default()
    };
    let artifacts_root = backup_artifact_root(backup_dir);
    let mut expected_keys = BTreeSet::new();
    for entry in &manifest.artifacts {
        expected_keys.insert(entry.storage_key.clone());
        let path = artifacts_root.join(&entry.storage_key);
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
                check.corrupt = check.corrupt.saturating_add(1);
                issues.push("artifact_corrupt".to_owned());
            }
            Ok(_metadata) => match sha256_file(&path) {
                Ok((hash, size)) if hash == entry.sha256.hex() && size == entry.size_bytes => {
                    check.verified = check.verified.saturating_add(1);
                    check.total_bytes = check.total_bytes.saturating_add(size);
                }
                _ => {
                    check.corrupt = check.corrupt.saturating_add(1);
                    issues.push("artifact_corrupt".to_owned());
                }
            },
            Err(_) => {
                check.missing = check.missing.saturating_add(1);
                issues.push("artifact_missing".to_owned());
            }
        }
    }
    let mut files = Vec::new();
    let mut unsafe_entries = 0_u64;
    if walk_regular_files(
        &artifacts_root,
        &artifacts_root,
        &mut files,
        &mut unsafe_entries,
    )
    .is_err()
    {
        issues.push("artifact_scan_failed".to_owned());
    }
    check.unsafe_entries = unsafe_entries;
    if unsafe_entries > 0 {
        issues.push("artifact_unsafe_entry".to_owned());
    }
    for (key, _) in &files {
        if !expected_keys.contains(key) {
            check.extra = check.extra.saturating_add(1);
            issues.push("artifact_extra".to_owned());
        }
    }
    issues.sort();
    issues.dedup();
    (check, issues)
}

async fn database_summary_from_pool(pool: &PgPool) -> Result<OpsBackupDatabaseSummary, CliError> {
    load_backup_database_summary(pool)
        .await
        .map_err(|error| CliError::config(format!("database metadata query failed: {error}")))
}

fn copy_artifact_tree(source_root: &Path, destination_root: &Path) -> Result<(u64, u64), CliError> {
    let mut files = Vec::new();
    let mut unsafe_entries = 0_u64;
    walk_regular_files(source_root, source_root, &mut files, &mut unsafe_entries)?;
    if unsafe_entries > 0 {
        return Err(CliError::config(
            "source artifact root contains symlinks or unsafe entries; refusing to copy",
        ));
    }
    let mut copied = 0_u64;
    let mut bytes_copied = 0_u64;
    for (key, path) in files {
        let destination = destination_root.join(&key);
        let (hash, size) = copy_file_with_hash(&path, &destination)?;
        let expected = key.rsplit('/').next().unwrap_or_default().to_owned();
        if hash != expected {
            return Err(CliError::config(
                "source artifact content hash does not match its content-addressed key",
            ));
        }
        copied = copied.saturating_add(1);
        bytes_copied = bytes_copied.saturating_add(size);
    }
    Ok((copied, bytes_copied))
}

fn find_tool(arg_value: Option<String>, env_name: &str, default_name: &str) -> String {
    arg_value
        .or_else(|| env::var(env_name).ok())
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| default_name.to_owned())
}

fn tool_unavailable_message(tool: &str, env_name: &str) -> String {
    format!(
        "{tool} is not available; install PostgreSQL client tools or set {env_name} to the \
         executable path (no fake backup/restore was performed)"
    )
}

fn run_tool_to_file(
    tool: &str,
    tool_label: &str,
    env_name: &str,
    args: &[String],
    parts: &PgConnectionParts,
    stdout_path: &Path,
) -> Result<(), CliError> {
    let mut command = Command::new(tool);
    apply_pg_env(&mut command, parts, None);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let output = command.output().map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            tool_blocked(tool_unavailable_message(tool_label, env_name))
        } else {
            CliError::config(format!("failed to launch {tool}: {}", error.kind()))
        }
    })?;
    if !output.status.success() {
        let _ = fs::remove_file(stdout_path);
        let code = output
            .status
            .code()
            .map_or_else(|| "signal".to_owned(), |code| code.to_string());
        return Err(CliError::config(format!(
            "{tool} failed with status {code}: {}",
            redact_stderr(&output.stderr)
        )));
    }
    restrict_file_permissions(stdout_path);
    Ok(())
}

fn cleanup_failed_backup(backup_dir: &Path, created_dir: bool) {
    if created_dir {
        let _ = fs::remove_dir_all(backup_dir);
    }
}

/// `submit ops backup create`.
///
/// # Errors
///
/// Returns usage/config errors or the tool-blocked exit error when `pg_dump` is unavailable.
pub(crate) fn cmd_create(args: &[String], json_output: bool) -> Result<u8, CliError> {
    reject_secret_argv(args)?;
    let mut backup_dir: Option<PathBuf> = None;
    let mut database_url_env = DATABASE_URL_ENV_DEFAULT.to_owned();
    let mut artifact_root: Option<PathBuf> = None;
    let mut pg_dump_tool: Option<String> = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--backup-dir" => {
                backup_dir = Some(PathBuf::from(parse_flag_value(
                    args,
                    &mut index,
                    "--backup-dir",
                )?));
            }
            "--database-url-env" => {
                database_url_env = parse_flag_value(args, &mut index, "--database-url-env")?;
            }
            "--artifact-root" => {
                artifact_root = Some(PathBuf::from(parse_flag_value(
                    args,
                    &mut index,
                    "--artifact-root",
                )?));
            }
            "--pg-dump-tool" => {
                pg_dump_tool = Some(parse_flag_value(args, &mut index, "--pg-dump-tool")?);
            }
            other => {
                return Err(CliError::usage(format!(
                    "unknown ops backup create option: {other}"
                )));
            }
        }
    }
    let backup_dir = backup_dir.ok_or_else(|| CliError::usage("create requires --backup-dir"))?;
    let artifact_root = artifact_root
        .or_else(|| {
            env::var(ARTIFACT_ROOT_ENV)
                .ok()
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        })
        .ok_or_else(|| {
            CliError::usage("create requires --artifact-root or ATRIUM_ARTIFACT_ROOT")
        })?;
    let database_url = read_env_secret(&database_url_env)?;
    let pg_parts = parse_pg_url(&database_url)?;
    let source_root = fs::canonicalize(&artifact_root).map_err(|error| {
        CliError::config(format!("artifact root is unavailable: {}", error.kind()))
    })?;
    let root_metadata = fs::symlink_metadata(&source_root).map_err(|error| {
        CliError::config(format!("artifact root is unavailable: {}", error.kind()))
    })?;
    if !root_metadata.is_dir() {
        return Err(CliError::config("artifact root is not a directory"));
    }
    let mut created_backup_dir = false;
    match fs::symlink_metadata(&backup_dir) {
        Ok(metadata) if metadata.is_dir() => {
            let empty = fs::read_dir(&backup_dir)
                .map_err(|error| {
                    CliError::config(format!("backup directory is unreadable: {}", error.kind()))
                })?
                .next()
                .is_none();
            if !empty {
                return Err(CliError::config(
                    "backup directory already exists and is not empty; refusing to overwrite",
                ));
            }
        }
        Ok(_) => {
            return Err(CliError::config(
                "backup path exists and is not a directory",
            ));
        }
        Err(_) => {
            fs::create_dir_all(&backup_dir).map_err(|error| {
                CliError::config(format!(
                    "failed to create backup directory: {}",
                    error.kind()
                ))
            })?;
            created_backup_dir = true;
        }
    }
    restrict_dir_permissions(&backup_dir);
    let result = (|| -> Result<OpsBackupCreateResult, CliError> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| CliError::config("failed to start async runtime"))?;
        let pool = connect_env(&runtime, &database_url)?;
        let source_store = ArtifactStore::new(ArtifactConfig::new(
            source_root.clone(),
            DEFAULT_ARTIFACT_MAX_BYTES,
        ));
        let verification = runtime
            .block_on(verify_backup(&pool, &source_store))
            .map_err(|error| {
                CliError::config(format!("source artifact verification failed: {error}"))
            })?;
        if !verification.is_healthy() {
            return Err(CliError::config(
                "source artifact store is not healthy; refusing to create a backup",
            ));
        }
        let database_summary = runtime
            .block_on(database_summary_from_pool(&pool))
            .map_err(|error| CliError::config(error.message))?;
        let created_at = now_timestamp()?;
        let dump_path = backup_dir.join(OPS_BACKUP_DUMP_FILE_NAME);
        let tool = find_tool(pg_dump_tool.clone(), "ATRIUM_PG_DUMP", "pg_dump");
        let tool_args = vec![
            "-Fc".to_owned(),
            "--no-owner".to_owned(),
            "--no-privileges".to_owned(),
            "--file".to_owned(),
            dump_path.to_string_lossy().into_owned(),
        ];
        run_tool_to_file(
            &tool,
            "pg_dump",
            "ATRIUM_PG_DUMP",
            &tool_args,
            &pg_parts,
            &dump_path,
        )?;
        let (dump_hex, dump_size) = sha256_file(&dump_path)
            .map_err(|_| CliError::config("failed to hash database dump"))?;
        if dump_size == 0 {
            return Err(CliError::config("pg_dump produced an empty dump file"));
        }
        let backup_artifacts_root = backup_artifact_root(&backup_dir);
        fs::create_dir_all(&backup_artifacts_root).map_err(|error| {
            CliError::config(format!(
                "failed to create backup artifacts directory: {}",
                error.kind()
            ))
        })?;
        let (artifacts_copied, artifact_bytes) =
            copy_artifact_tree(&source_root, &backup_artifacts_root)?;
        let mut files = Vec::new();
        let mut unsafe_entries = 0_u64;
        walk_regular_files(
            &backup_artifacts_root,
            &backup_artifacts_root,
            &mut files,
            &mut unsafe_entries,
        )?;
        if unsafe_entries > 0 {
            return Err(CliError::config(
                "backup artifact snapshot contains unsafe entries",
            ));
        }
        let mut artifacts = Vec::with_capacity(files.len());
        for (key, path) in files {
            let (hash, size) = sha256_file(&path)
                .map_err(|_| CliError::config("failed to hash backup artifact"))?;
            artifacts.push(OpsBackupArtifactEntry {
                storage_key: key,
                sha256: sha256_hash(&hash)?,
                size_bytes: size,
            });
        }
        artifacts.sort_by(|left, right| left.storage_key.cmp(&right.storage_key));
        let manifest = OpsBackupManifest {
            format_version: OPS_BACKUP_FORMAT_VERSION,
            created_at,
            database: database_summary.clone(),
            dump: OpsBackupFileEntry {
                file: OPS_BACKUP_DUMP_FILE_NAME.to_owned(),
                sha256: sha256_hash(&dump_hex)?,
                size_bytes: dump_size,
            },
            artifacts,
        };
        manifest.validate().map_err(|issues| {
            CliError::config(format!(
                "manifest validation failed ({} issues)",
                issues.len()
            ))
        })?;
        let manifest_bytes = serde_json::to_vec_pretty(&manifest)
            .map_err(|_| CliError::config("failed to encode backup manifest"))?;
        let mut manifest_bytes_with_newline = manifest_bytes;
        manifest_bytes_with_newline.push(b'\n');
        let path = manifest_path(&backup_dir);
        fs::write(&path, &manifest_bytes_with_newline).map_err(|error| {
            CliError::config(format!("failed to write backup manifest: {}", error.kind()))
        })?;
        restrict_file_permissions(&path);
        let manifest_sha256 = sha256_hash(&sha256_bytes(&manifest_bytes_with_newline))?;
        Ok(OpsBackupCreateResult {
            format_version: OPS_BACKUP_FORMAT_VERSION,
            created_at,
            manifest_sha256,
            dump_sha256: sha256_hash(&dump_hex)?,
            artifacts_copied,
            artifact_bytes,
            database: database_summary,
        })
    })();
    match result {
        Ok(result) => {
            let value = serde_json::to_value(&result)
                .map_err(|_| CliError::config("json encode failed"))?;
            let human = format!(
                "backup created: {} artifacts ({} bytes), metadata digest {}, healthy counts verified",
                result.artifacts_copied, result.artifact_bytes, result.database.metadata_digest
            );
            write_json_output(json_output, &value, &human)?;
            Ok(0)
        }
        Err(error) => {
            cleanup_failed_backup(&backup_dir, created_backup_dir);
            Err(error)
        }
    }
}

struct VerifySummary {
    result: OpsBackupVerifyResult,
    database_checked: bool,
}

fn verify_backup_dir(
    runtime: &tokio::runtime::Runtime,
    backup_dir: &Path,
    database_url: Option<&str>,
) -> Result<VerifySummary, CliError> {
    let verified_at = now_timestamp()?;
    let Ok(manifest) = read_manifest(backup_dir) else {
        return Ok(VerifySummary {
            result: OpsBackupVerifyResult {
                format_version: 0,
                verified_at,
                valid: false,
                manifest_valid: false,
                dump: OpsBackupFileCheck::default(),
                artifacts: OpsBackupArtifactCheck::default(),
                database: OpsBackupDatabaseCheck::default(),
                issues: vec!["manifest_invalid".to_owned()],
            },
            database_checked: false,
        });
    };
    let (dump, mut issues) = validate_backup_files(backup_dir, &manifest);
    let (artifacts, artifact_issues) = validate_backup_artifacts(backup_dir, &manifest);
    issues.extend(artifact_issues);
    let mut database_check = OpsBackupDatabaseCheck::default();
    let mut database_checked = false;
    if let Some(database_url) = database_url {
        database_checked = true;
        match connect_env(runtime, database_url) {
            Ok(pool) => {
                let summary = runtime.block_on(database_summary_from_pool(&pool));
                match summary {
                    Ok(summary) => {
                        database_check.checked = true;
                        database_check.table_counts_match = summary
                            .table_counts
                            .matches(&manifest.database.table_counts);
                        for field in summary
                            .table_counts
                            .mismatched_fields(&manifest.database.table_counts)
                        {
                            issues.push(format!("table_count_mismatch:{field}"));
                        }
                        database_check.metadata_digest_matches =
                            !manifest.database.metadata_digest.is_empty()
                                && summary.metadata_digest == manifest.database.metadata_digest;
                        if !database_check.metadata_digest_matches {
                            issues.push("metadata_digest_mismatch".to_owned());
                        }
                        let backup_store = ArtifactStore::new(ArtifactConfig::new(
                            backup_artifact_root(backup_dir),
                            DEFAULT_ARTIFACT_MAX_BYTES,
                        ));
                        match runtime.block_on(verify_backup(&pool, &backup_store)) {
                            Ok(report) => {
                                let view = verification_view(&report, verified_at);
                                database_check.artifacts_healthy = view.healthy;
                                if !view.healthy {
                                    issues.push("verify_backup_unhealthy".to_owned());
                                }
                                if view.total_artifacts != manifest.database.total_artifacts
                                    || view.active_artifacts != manifest.database.active_artifacts
                                    || view.soft_deleted_artifacts
                                        != manifest.database.soft_deleted_artifacts
                                    || view.purged_artifacts != manifest.database.purged_artifacts
                                    || view.total_metadata_bytes
                                        != manifest.database.total_metadata_bytes
                                {
                                    database_check.table_counts_match = false;
                                    issues.push("artifact_summary_mismatch".to_owned());
                                }
                                database_check.verification = Some(view);
                            }
                            Err(_) => {
                                issues.push("verify_backup_failed".to_owned());
                            }
                        }
                    }
                    Err(_) => issues.push("database_metadata_unavailable".to_owned()),
                }
                runtime.block_on(pool.close());
            }
            Err(_) => issues.push("database_unavailable".to_owned()),
        }
    }
    issues.sort();
    issues.dedup();
    let dump_ok = dump.present && dump.size_ok && dump.sha256_ok;
    let artifacts_ok = artifacts.missing == 0
        && artifacts.corrupt == 0
        && artifacts.extra == 0
        && artifacts.unsafe_entries == 0;
    let database_ok = !database_checked
        || (database_check.checked
            && database_check.table_counts_match
            && database_check.metadata_digest_matches
            && database_check.artifacts_healthy);
    let valid = dump_ok && artifacts_ok && database_ok && issues.is_empty();
    Ok(VerifySummary {
        result: OpsBackupVerifyResult {
            format_version: manifest.format_version,
            verified_at,
            valid,
            manifest_valid: true,
            dump,
            artifacts,
            database: database_check,
            issues,
        },
        database_checked,
    })
}

/// `submit ops backup verify`.
///
/// # Errors
///
/// Returns usage/config errors. Verification failures print a report and return exit code 6.
pub(crate) fn cmd_verify(args: &[String], json_output: bool) -> Result<u8, CliError> {
    reject_secret_argv(args)?;
    let mut backup_dir: Option<PathBuf> = None;
    let mut database_url_env: Option<String> = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--backup-dir" => {
                backup_dir = Some(PathBuf::from(parse_flag_value(
                    args,
                    &mut index,
                    "--backup-dir",
                )?));
            }
            "--database-url-env" => {
                database_url_env = Some(parse_flag_value(args, &mut index, "--database-url-env")?);
            }
            other => {
                return Err(CliError::usage(format!(
                    "unknown ops backup verify option: {other}"
                )));
            }
        }
    }
    let backup_dir = backup_dir.ok_or_else(|| CliError::usage("verify requires --backup-dir"))?;
    if !backup_dir.is_dir() {
        return Err(CliError::config(
            "backup directory does not exist or is not a directory",
        ));
    }
    let database_url = match database_url_env {
        Some(name) => Some(read_env_secret(&name)?),
        None => env::var(DATABASE_URL_ENV_DEFAULT)
            .ok()
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty()),
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| CliError::config("failed to start async runtime"))?;
    let summary = verify_backup_dir(&runtime, &backup_dir, database_url.as_deref())?;
    let value = serde_json::to_value(&summary.result)
        .map_err(|_| CliError::config("json encode failed"))?;
    let human = format!(
        "backup verify: valid={} dump={}/{}/{} artifacts verified={}/{} missing={} corrupt={} extra={} database_checked={} issues={}",
        summary.result.valid,
        summary.result.dump.present,
        summary.result.dump.size_ok,
        summary.result.dump.sha256_ok,
        summary.result.artifacts.verified,
        summary.result.artifacts.expected,
        summary.result.artifacts.missing,
        summary.result.artifacts.corrupt,
        summary.result.artifacts.extra,
        summary.database_checked,
        if summary.result.issues.is_empty() {
            "none".to_owned()
        } else {
            summary.result.issues.join(",")
        }
    );
    write_json_output(json_output, &value, &human)?;
    Ok(if summary.result.valid {
        0
    } else {
        EXIT_VERIFY_FAILED
    })
}

fn copy_verified_snapshot(
    backup_dir: &Path,
    manifest: &OpsBackupManifest,
    destination_root: &Path,
) -> Result<(u64, u64), CliError> {
    let source_root = backup_artifact_root(backup_dir);
    let mut copied = 0_u64;
    let mut bytes = 0_u64;
    for entry in &manifest.artifacts {
        let source = source_root.join(&entry.storage_key);
        let destination = destination_root.join(&entry.storage_key);
        let (hash, size) = copy_file_with_hash(&source, &destination)?;
        if hash != entry.sha256.hex() || size != entry.size_bytes {
            return Err(verify_failed("restored artifact hash/size mismatch"));
        }
        copied = copied.saturating_add(1);
        bytes = bytes.saturating_add(size);
    }
    Ok((copied, bytes))
}

fn drop_temp_database(runtime: &tokio::runtime::Runtime, admin_url: &str, db_name: &str) -> bool {
    let Ok(admin_pool) = now_pool_url_connect(runtime, admin_url) else {
        return false;
    };
    let quoted = format!("\"{}\"", db_name.replace('"', "\"\""));
    let sql = format!("DROP DATABASE IF EXISTS {quoted} WITH (FORCE)");
    runtime.block_on(async {
        let result = sqlx::query(sqlx::AssertSqlSafe(sql))
            .execute(&admin_pool)
            .await
            .is_ok();
        admin_pool.close().await;
        result
    })
}

/// `submit ops backup restore-drill`.
///
/// # Errors
///
/// Returns usage/config errors and the tool-blocked exit error when `pg_restore` is unavailable.
pub(crate) fn cmd_restore_drill(args: &[String], json_output: bool) -> Result<u8, CliError> {
    reject_secret_argv(args)?;
    let mut backup_dir: Option<PathBuf> = None;
    let mut admin_env: Option<String> = None;
    let mut pg_restore_tool: Option<String> = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--backup-dir" => {
                backup_dir = Some(PathBuf::from(parse_flag_value(
                    args,
                    &mut index,
                    "--backup-dir",
                )?));
            }
            "--admin-database-url-env" => {
                admin_env = Some(parse_flag_value(
                    args,
                    &mut index,
                    "--admin-database-url-env",
                )?);
            }
            "--pg-restore-tool" => {
                pg_restore_tool = Some(parse_flag_value(args, &mut index, "--pg-restore-tool")?);
            }
            other => {
                return Err(CliError::usage(format!(
                    "unknown ops backup restore-drill option: {other}"
                )));
            }
        }
    }
    let backup_dir =
        backup_dir.ok_or_else(|| CliError::usage("restore-drill requires --backup-dir"))?;
    let admin_env = admin_env
        .ok_or_else(|| CliError::usage("restore-drill requires --admin-database-url-env"))?;
    if !backup_dir.is_dir() {
        return Err(CliError::config(
            "backup directory does not exist or is not a directory",
        ));
    }
    let admin_url = read_env_secret(&admin_env)?;
    let admin_parts = parse_pg_url(&admin_url)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| CliError::config("failed to start async runtime"))?;
    let precheck = verify_backup_dir(&runtime, &backup_dir, None)?;
    let verified_at = now_timestamp()?;
    if !precheck.result.valid {
        let result = OpsRestoreDrillResult {
            format_version: precheck.result.format_version,
            verified_at,
            completed: false,
            restored_clean_database: false,
            artifacts_copied: 0,
            artifact_bytes: 0,
            table_counts_match: false,
            metadata_digest_matches: false,
            verification: None,
            cleanup_completed: true,
            issues: {
                let mut issues = precheck.result.issues;
                if issues.is_empty() {
                    issues.push("backup_verification_failed".to_owned());
                }
                issues
            },
        };
        let value =
            serde_json::to_value(&result).map_err(|_| CliError::config("json encode failed"))?;
        let human = format!(
            "restore drill: completed={} issues={}",
            result.completed,
            result.issues.join(",")
        );
        write_json_output(json_output, &value, &human)?;
        return Ok(EXIT_VERIFY_FAILED);
    }
    let manifest = read_manifest(&backup_dir)?;
    let tool = find_tool(pg_restore_tool, "ATRIUM_PG_RESTORE", "pg_restore");
    let temp_db_name = format!("atrium_restore_drill_{}", Uuid::now_v7().simple());
    let quoted_db = format!("\"{}\"", temp_db_name.replace('"', "\"\""));
    let create_sql = format!("CREATE DATABASE {quoted_db}");
    let admin_pool = now_pool_url_connect(&runtime, &admin_url)?;
    let created = runtime.block_on(async {
        let result = sqlx::query(sqlx::AssertSqlSafe(create_sql))
            .execute(&admin_pool)
            .await
            .is_ok();
        admin_pool.close().await;
        result
    });
    if !created {
        return Err(CliError::config(
            "failed to create disposable drill database",
        ));
    }
    let work_root = env::temp_dir().join(format!("atrium-restore-drill-{}", Uuid::now_v7()));
    restrict_dir_permissions(&work_root);
    let restored_root = work_root.join(OPS_BACKUP_ARTIFACTS_DIR);
    fs::create_dir_all(&restored_root).map_err(|error| {
        let _ = drop_temp_database(&runtime, &admin_url, &temp_db_name);
        CliError::config(format!(
            "failed to create temporary artifact root: {}",
            error.kind()
        ))
    })?;
    let outcome = (|| -> Result<OpsRestoreDrillResult, CliError> {
        let (artifacts_copied, artifact_bytes) =
            copy_verified_snapshot(&backup_dir, &manifest, &restored_root)?;
        let dump_path = backup_dir.join(&manifest.dump.file);
        let mut command = Command::new(&tool);
        apply_pg_env(&mut command, &admin_parts, Some(&temp_db_name));
        command
            .args([
                "--no-owner",
                "--no-privileges",
                "--exit-on-error",
                "--dbname",
                &temp_db_name,
            ])
            .arg(&dump_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        let output = command.output().map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                tool_blocked(tool_unavailable_message("pg_restore", "ATRIUM_PG_RESTORE"))
            } else {
                CliError::config(format!("failed to launch {tool}: {}", error.kind()))
            }
        })?;
        if !output.status.success() {
            return Ok(OpsRestoreDrillResult {
                format_version: manifest.format_version,
                verified_at,
                completed: false,
                restored_clean_database: true,
                artifacts_copied,
                artifact_bytes,
                table_counts_match: false,
                metadata_digest_matches: false,
                verification: None,
                cleanup_completed: false,
                issues: vec!["pg_restore_failed".to_owned()],
            });
        }
        let temp_url = with_url_database(&admin_url, &temp_db_name)?;
        let temp_pool = now_pool_url_connect(&runtime, &temp_url)?;
        let summary = runtime.block_on(database_summary_from_pool(&temp_pool))?;
        let restored_store = ArtifactStore::new(ArtifactConfig::new(
            restored_root.clone(),
            DEFAULT_ARTIFACT_MAX_BYTES,
        ));
        let report = runtime
            .block_on(verify_backup(&temp_pool, &restored_store))
            .map_err(|error| CliError::config(format!("restore verification failed: {error}")))?;
        let view = verification_view(&report, verified_at);
        let mut issues = Vec::new();
        let table_counts_match = summary
            .table_counts
            .matches(&manifest.database.table_counts);
        for field in summary
            .table_counts
            .mismatched_fields(&manifest.database.table_counts)
        {
            issues.push(format!("table_count_mismatch:{field}"));
        }
        let metadata_digest_matches = !manifest.database.metadata_digest.is_empty()
            && summary.metadata_digest == manifest.database.metadata_digest;
        if !metadata_digest_matches {
            issues.push("metadata_digest_mismatch".to_owned());
        }
        if !view.healthy {
            issues.push("verify_backup_unhealthy".to_owned());
        }
        if view.total_artifacts != manifest.database.total_artifacts
            || view.active_artifacts != manifest.database.active_artifacts
            || view.soft_deleted_artifacts != manifest.database.soft_deleted_artifacts
            || view.purged_artifacts != manifest.database.purged_artifacts
            || view.total_metadata_bytes != manifest.database.total_metadata_bytes
        {
            issues.push("artifact_summary_mismatch".to_owned());
        }
        if view.stored_blobs != u64::try_from(manifest.artifacts.len()).unwrap_or(0) {
            issues.push("artifact_file_count_mismatch".to_owned());
        }
        runtime.block_on(temp_pool.close());
        let completed = issues.is_empty();
        Ok(OpsRestoreDrillResult {
            format_version: manifest.format_version,
            verified_at,
            completed,
            restored_clean_database: true,
            artifacts_copied,
            artifact_bytes,
            table_counts_match,
            metadata_digest_matches,
            verification: Some(view),
            cleanup_completed: false,
            issues,
        })
    })();
    let db_dropped = drop_temp_database(&runtime, &admin_url, &temp_db_name);
    let work_removed = fs::remove_dir_all(&work_root).is_ok() || !work_root.exists();
    let cleanup_completed = db_dropped && work_removed;
    let result = match outcome {
        Ok(mut result) => {
            result.cleanup_completed = cleanup_completed;
            if !cleanup_completed {
                result.completed = false;
                result.issues.push("cleanup_failed".to_owned());
            }
            result
        }
        Err(error) => {
            return Err(error);
        }
    };
    let value =
        serde_json::to_value(&result).map_err(|_| CliError::config("json encode failed"))?;
    let human = format!(
        "restore drill: completed={} clean_db={} artifacts={} ({}) bytes table_counts={} digest={} cleanup={} issues={}",
        result.completed,
        result.restored_clean_database,
        result.artifacts_copied,
        result.artifact_bytes,
        result.table_counts_match,
        result.metadata_digest_matches,
        result.cleanup_completed,
        if result.issues.is_empty() {
            "none".to_owned()
        } else {
            result.issues.join(",")
        }
    );
    write_json_output(json_output, &value, &human)?;
    Ok(if result.completed {
        0
    } else {
        EXIT_VERIFY_FAILED
    })
}
