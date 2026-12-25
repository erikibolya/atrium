//! Bounded, path-contained collection of proof artifacts from a run worktree.
//!
//! Agents/adapters write visual proof files under `<worktree>/.atrium/proof/`. Collection is
//! deterministic (sorted by filename), bounded by artifact count and per-type byte caps, never
//! follows symlinks/reparse points or paths outside the worktree, and computes content hashes
//! while streaming file bytes. Unsupported files are skipped; malformed/oversized proof files
//! produce a fixed error so the executor classifies the failure as infrastructure without
//! pretending a proof round exists.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use atrium_contracts::capture::RoundArtifactKind;
use atrium_contracts::ids::Sha256Hash;
use sha2::{Digest, Sha256};

/// Relative directory inside the run worktree where proof outputs are collected.
pub const PROOF_DIRECTORY: &str = ".atrium/proof";
/// Maximum files collected into one proof round.
pub const MAX_COLLECTED_PROOF_ARTIFACTS: usize = 12;
/// Maximum image proof bytes (25 MiB).
pub const MAX_PROOF_IMAGE_BYTES: u64 = 25 * 1024 * 1024;
/// Maximum video proof bytes (500 MiB).
pub const MAX_PROOF_VIDEO_BYTES: u64 = 500 * 1024 * 1024;
/// Maximum trace/manifest JSON proof bytes (5 MiB).
pub const MAX_PROOF_JSON_BYTES: u64 = 5 * 1024 * 1024;

/// Fixed, secret-free proof collection error.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProofCollectError {
    /// Proof directory or file escaped the worktree / was a symlink.
    #[error("proof artifact path containment check failed")]
    UnsafePath,
    /// A proof artifact exceeded its configured byte cap.
    #[error("proof artifact exceeds its configured size cap")]
    TooLarge,
    /// Too many proof files were present under the proof directory.
    #[error("too many proof artifacts for one proof round")]
    TooManyArtifacts,
    /// Filesystem IO failed.
    #[error("proof artifact IO failed")]
    Io,
}

/// One collected proof artifact ready for upload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectedProofArtifact {
    /// Worker-local absolute path used only during upload.
    pub path: PathBuf,
    /// Safe display filename relative to the proof directory.
    pub filename: String,
    /// Round artifact kind.
    pub kind: RoundArtifactKind,
    /// Expected lowercase MIME type derived from the extension.
    pub mime: String,
    /// Content hash `sha256:<64 lowercase hex>`.
    pub sha256: Sha256Hash,
    /// File byte size.
    pub size_bytes: u64,
}

/// Collected bounded proof output set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectedProof {
    /// Artifacts sorted by filename.
    pub artifacts: Vec<CollectedProofArtifact>,
}

/// Returns the canonical proof directory path under `worktree_root` when it exists.
fn proof_directory(worktree_root: &Path) -> Result<Option<PathBuf>, ProofCollectError> {
    let root = fs::canonicalize(worktree_root).map_err(|_| ProofCollectError::Io)?;
    let candidate = root.join(PROOF_DIRECTORY);
    let metadata = match fs::symlink_metadata(&candidate) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(ProofCollectError::Io),
    };
    if is_link_like(&metadata) || !metadata.is_dir() {
        return Err(ProofCollectError::UnsafePath);
    }
    let canonical = fs::canonicalize(&candidate).map_err(|_| ProofCollectError::Io)?;
    if !canonical.starts_with(&root) || canonical != root.join(PROOF_DIRECTORY) {
        return Err(ProofCollectError::UnsafePath);
    }
    Ok(Some(canonical))
}

#[cfg(windows)]
fn is_link_like(metadata: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt as _;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
    metadata.file_type().is_symlink()
        || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn is_link_like(metadata: &fs::Metadata) -> bool {
    metadata.file_type().is_symlink()
}

fn classify_file(filename: &str) -> Option<(RoundArtifactKind, &'static str)> {
    let lower = filename.to_ascii_lowercase();
    let extension = lower.rsplit_once('.').map(|(_, ext)| ext)?;
    match extension {
        "png" => Some((classify_image_kind(&lower), "image/png")),
        "jpg" | "jpeg" => Some((classify_image_kind(&lower), "image/jpeg")),
        "webp" => Some((classify_image_kind(&lower), "image/webp")),
        "mp4" => Some((RoundArtifactKind::Video, "video/mp4")),
        "webm" => Some((RoundArtifactKind::Video, "video/webm")),
        "json" => {
            if lower.contains("trace") {
                Some((RoundArtifactKind::Trace, "application/json"))
            } else {
                Some((RoundArtifactKind::Manifest, "application/json"))
            }
        }
        _ => None,
    }
}

fn classify_image_kind(lower: &str) -> RoundArtifactKind {
    if lower.contains("contact") {
        RoundArtifactKind::ContactSheet
    } else if lower.contains("annotated") {
        RoundArtifactKind::AnnotatedPng
    } else {
        RoundArtifactKind::Screenshot
    }
}

fn max_bytes_for_kind(kind: RoundArtifactKind) -> u64 {
    match kind {
        RoundArtifactKind::Video => MAX_PROOF_VIDEO_BYTES,
        RoundArtifactKind::Trace | RoundArtifactKind::Manifest => MAX_PROOF_JSON_BYTES,
        RoundArtifactKind::AnnotatedPng
        | RoundArtifactKind::Screenshot
        | RoundArtifactKind::ContactSheet => MAX_PROOF_IMAGE_BYTES,
    }
}

fn hash_file(path: &Path, cap: u64) -> Result<(String, u64), ProofCollectError> {
    let mut file = File::open(path).map_err(|_| ProofCollectError::Io)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 64 * 1024];
    let mut total = 0_u64;
    loop {
        let read = file.read(&mut buffer).map_err(|_| ProofCollectError::Io)?;
        if read == 0 {
            break;
        }
        total = total
            .checked_add(u64::try_from(read).map_err(|_| ProofCollectError::Io)?)
            .ok_or(ProofCollectError::TooLarge)?;
        if total > cap {
            return Err(ProofCollectError::TooLarge);
        }
        hasher.update(&buffer[..read]);
    }
    let mut hex = String::with_capacity(64);
    for byte in hasher.finalize() {
        use std::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
    }
    Ok((format!("sha256:{hex}"), total))
}

/// Collects proof artifacts from `<worktree>/.atrium/proof/`.
///
/// Returns `Ok(None)` when the proof directory does not exist (non-visual runs are unaffected).
/// Path traversal, symlink/reparse points, oversize files or too many files return fixed errors.
///
/// # Errors
///
/// Returns [`ProofCollectError`] for containment, cap or IO failures.
pub fn collect_worktree_proof(
    worktree_root: &Path,
) -> Result<Option<CollectedProof>, ProofCollectError> {
    let Some(directory) = proof_directory(worktree_root)? else {
        return Ok(None);
    };
    let mut names: Vec<String> = Vec::new();
    for entry in fs::read_dir(&directory).map_err(|_| ProofCollectError::Io)? {
        let entry = entry.map_err(|_| ProofCollectError::Io)?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path).map_err(|_| ProofCollectError::Io)?;
        if is_link_like(&metadata) || !metadata.is_file() {
            if is_link_like(&metadata) {
                return Err(ProofCollectError::UnsafePath);
            }
            continue;
        }
        if classify_file(&name).is_some() {
            names.push(name);
        }
    }
    names.sort();
    if names.len() > MAX_COLLECTED_PROOF_ARTIFACTS {
        return Err(ProofCollectError::TooManyArtifacts);
    }
    let mut artifacts = Vec::with_capacity(names.len());
    for name in names {
        let Some((kind, mime)) = classify_file(&name) else {
            continue;
        };
        let path = directory.join(&name);
        let metadata = fs::symlink_metadata(&path).map_err(|_| ProofCollectError::Io)?;
        if is_link_like(&metadata) || !metadata.is_file() {
            return Err(ProofCollectError::UnsafePath);
        }
        let cap = max_bytes_for_kind(kind);
        if metadata.len() > cap {
            return Err(ProofCollectError::TooLarge);
        }
        let canonical = fs::canonicalize(&path).map_err(|_| ProofCollectError::Io)?;
        if canonical.parent() != Some(directory.as_path()) {
            return Err(ProofCollectError::UnsafePath);
        }
        let (sha256, size_bytes) = hash_file(&canonical, cap)?;
        let sha256 = Sha256Hash::parse(&sha256).map_err(|_| ProofCollectError::Io)?;
        artifacts.push(CollectedProofArtifact {
            path: canonical,
            filename: name,
            kind,
            mime: mime.to_owned(),
            sha256,
            size_bytes,
        });
    }
    if artifacts.is_empty() {
        return Ok(None);
    }
    Ok(Some(CollectedProof { artifacts }))
}
