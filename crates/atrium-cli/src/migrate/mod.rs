//! P8-03: verified transfers through the ops API and offline verification.
mod export;
mod import;

use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};

use reqwest::blocking::{RequestBuilder, Response};
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{ApiClient, CliError, GlobalOptions, print_output};

const JSON_LIMIT: u64 = 64 << 20;
const IMPORT_MEDIA_LIMIT: u64 = 64 << 20;
type Result<T> = std::result::Result<T, CliError>;

pub(super) fn run(options: &GlobalOptions) -> Result<u8> {
    let args: Vec<_> = options.args.iter().map(String::as_str).collect();
    let report = match args.as_slice() {
        ["migrate", "import", flags @ ..] => import::upload(options, flags)?,
        ["export", "project", id, "--output", dir] => {
            let project =
                Uuid::parse_str(id).map_err(|_| CliError::usage("expected project UUID"))?;
            export::download(options, project, Path::new(dir))?
        }
        ["export", "verify", "--dir", dir] => export::verify(Path::new(dir))?,
        _ => return Err(CliError::usage("invalid migration command; see --help")),
    };
    print_output(options, &report, ToString::to_string)?;
    Ok(0)
}

fn client(options: &GlobalOptions) -> Result<ApiClient> {
    let mut token = std::env::var("ATRIUM_TOKEN").unwrap_or_default();
    if token.trim().is_empty()
        && let Some(path) = &options.token_file
    {
        let bytes = read_bytes(regular(path, 16 * 1024)?, 16 * 1024)?;
        token = String::from_utf8(bytes).map_err(|_| CliError::config("invalid token file"))?;
    }
    let token = token.trim();
    if token.is_empty() || !token.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(CliError::config("valid bearer token required"));
    }
    ApiClient::new(&options.server, Some(token.to_owned()))
}

fn request(api: &ApiClient, method: reqwest::Method, route: &str) -> RequestBuilder {
    let mut url = api.base.clone();
    url.set_path(&format!(
        "{}/api/v1/ops/{route}",
        api.base.path().trim_end_matches('/')
    ));
    api.http
        .request(method, url)
        .bearer_auth(api.token.as_deref().unwrap_or_default())
}

fn send(request: RequestBuilder) -> Result<Response> {
    let response = request
        .send()
        .map_err(|_| CliError::transport("migration request failed"))?;
    if !response.status().is_success() {
        return Err(CliError::api(format!(
            "migration request returned HTTP {}",
            response.status().as_u16()
        )));
    }
    Ok(response)
}

fn invalid() -> CliError {
    CliError {
        code: 6,
        message:
            "migration verification failed: check schema, paths, counts, sizes and SHA-256 digests"
                .into(),
    }
}

#[allow(clippy::needless_pass_by_value)] // map_err discards untrusted details
fn io_error(_: io::Error) -> CliError {
    CliError::config("migration I/O failed; check files, permissions and available space")
}

fn read_bytes(reader: impl Read, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(io_error)?;
    if bytes.len() as u64 > limit {
        return Err(invalid());
    }
    Ok(bytes)
}

fn parse<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    serde_json::from_slice(bytes).map_err(|_| invalid())
}

fn hash(bytes: &[u8]) -> String {
    format!("sha256:{:x}", Sha256::digest(bytes))
}

fn copy_verified(reader: impl Read, out: &mut impl Write, size: u64, digest: &str) -> Result<()> {
    if size > IMPORT_MEDIA_LIMIT {
        return Err(invalid());
    }
    let mut reader = reader.take(size + 1);
    let mut buf = vec![0; 64 * 1024];
    let mut sha = Sha256::new();
    loop {
        let n = reader.read(&mut buf).map_err(io_error)?;
        if n == 0 {
            break;
        }
        sha.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(io_error)?;
    }
    if reader.limit() != 1 || format!("sha256:{:x}", sha.finalize()) != digest {
        return Err(invalid());
    }
    Ok(())
}

fn hex(digest: &str) -> Result<&str> {
    digest
        .strip_prefix("sha256:")
        .filter(|s| s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
        .ok_or_else(invalid)
}

fn directory(dir: &Path) -> Result<()> {
    let mut path = PathBuf::new();
    for component in dir.components() {
        if component == Component::ParentDir {
            return Err(invalid());
        }
        path.push(component);
        if !fs::symlink_metadata(&path).map_err(io_error)?.is_dir() {
            return Err(invalid());
        }
    }
    Ok(())
}

fn regular(path: &Path, limit: u64) -> Result<File> {
    directory(path.parent().ok_or_else(invalid)?)?;
    let check = |meta: fs::Metadata| {
        #[cfg(unix)]
        if std::os::unix::fs::MetadataExt::nlink(&meta) != 1 {
            return Err(invalid());
        }
        if !meta.is_file() || meta.len() > limit {
            return Err(invalid());
        }
        Ok(())
    };
    check(fs::symlink_metadata(path).map_err(io_error)?)?;
    let file = File::open(path).map_err(io_error)?;
    check(file.metadata().map_err(io_error)?)?;
    Ok(file)
}

fn private_file(path: &Path) -> Result<File> {
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
        .read(true)
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(io_error)
}

// Enumerate only directories derived from validated names. Reject unexpected
// entries (including empty directories) without following them.
fn check_tree(root: &Path, files: &BTreeSet<PathBuf>) -> Result<()> {
    let mut dirs = BTreeSet::from([PathBuf::new(), PathBuf::from("artifacts")]);
    for path in files {
        dirs.extend(path.ancestors().skip(1).map(Path::to_owned));
    }
    let mut remaining = files.len() + dirs.len() - 1;
    for dir in &dirs {
        let parent = root.join(dir);
        directory(&parent)?;
        for entry in fs::read_dir(parent).map_err(io_error)? {
            let entry = entry.map_err(io_error)?;
            let name = dir.join(entry.file_name());
            let kind = entry.file_type().map_err(io_error)?;
            if !(kind.is_dir() && dirs.contains(&name) || kind.is_file() && files.contains(&name)) {
                return Err(invalid());
            }
            remaining = remaining.checked_sub(1).ok_or_else(invalid)?;
        }
    }
    if remaining != 0 {
        return Err(invalid());
    }
    Ok(())
}
