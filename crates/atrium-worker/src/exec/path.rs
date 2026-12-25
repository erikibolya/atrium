//! Canonical path containment and PATH-only executable resolution.

use std::fs;
use std::path::{Path, PathBuf};

use crate::exec::error::ExecError;

/// Returns true when `path` is equal to or below `root` (both canonical paths).
pub(crate) fn is_under_any(path: &Path, roots: &[PathBuf]) -> bool {
    roots.iter().any(|root| path.starts_with(root))
}

/// Canonicalizes an existing directory after requiring an absolute path.
pub(crate) fn canonical_existing_dir(path: &Path, label: &str) -> Result<PathBuf, ExecError> {
    if !path.is_absolute() {
        return Err(ExecError::InvalidPolicy(format!(
            "{label} must be an absolute path: {}",
            path.display()
        )));
    }
    let canonical = fs::canonicalize(path).map_err(|error| {
        ExecError::InvalidPolicy(format!(
            "{label} is unavailable: {} ({error})",
            path.display()
        ))
    })?;
    if !canonical.is_dir() {
        return Err(ExecError::InvalidPolicy(format!(
            "{label} is not a directory: {}",
            path.display()
        )));
    }
    Ok(canonical)
}

/// Canonicalizes a working directory and verifies it stays under an allowed root.
pub(crate) fn resolve_working_directory(
    cwd: &Path,
    allowed_roots: &[PathBuf],
) -> Result<PathBuf, ExecError> {
    if cwd.as_os_str().is_empty() {
        return Err(ExecError::InvalidWorkingDirectory(
            "working directory is required".to_owned(),
        ));
    }
    let canonical = fs::canonicalize(cwd).map_err(|error| {
        ExecError::InvalidWorkingDirectory(format!("{}: {error}", cwd.display()))
    })?;
    if !canonical.is_dir() {
        return Err(ExecError::InvalidWorkingDirectory(format!(
            "not a directory: {}",
            cwd.display()
        )));
    }
    if !is_under_any(&canonical, allowed_roots) {
        return Err(ExecError::WorkingDirectoryEscape(canonical));
    }
    Ok(canonical)
}

fn contains_path_separator(program: &str) -> bool {
    program.contains('/') || program.contains('\\')
}

fn validate_program_text(program: &str) -> Result<(), ExecError> {
    if program.is_empty() || program.contains('\0') || program.chars().any(char::is_control) {
        return Err(ExecError::InvalidArgument(
            "executable name is empty or contains control characters".to_owned(),
        ));
    }
    Ok(())
}

#[cfg(unix)]
fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let Ok(metadata) = fs::metadata(path) else {
        return false;
    };
    metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable_file(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|metadata| metadata.is_file())
}

fn candidate_names(program: &str) -> Vec<String> {
    #[cfg(windows)]
    {
        let mut names = vec![program.to_owned()];
        if !program.contains('.') {
            for extension in ["exe", "cmd", "bat", "com"] {
                names.push(format!("{program}.{extension}"));
            }
        }
        names
    }
    #[cfg(not(windows))]
    {
        vec![program.to_owned()]
    }
}

/// Resolves a direct program or shell executable against allowlisted tool dirs and roots.
///
/// Bare names are resolved only from `path_dirs` in order. Programs containing a path separator
/// are canonicalized and must resolve inside `allowed_roots` or `path_dirs`. Symlink escapes are
/// rejected.
pub(crate) fn resolve_executable(
    program: &str,
    cwd: &Path,
    path_dirs: &[PathBuf],
    allowed_roots: &[PathBuf],
) -> Result<String, ExecError> {
    validate_program_text(program)?;
    if contains_path_separator(program) || Path::new(program).is_absolute() {
        let candidate = PathBuf::from(program);
        let joined = if candidate.is_absolute() {
            candidate
        } else {
            cwd.join(candidate)
        };
        return resolve_executable_path(&joined, program, path_dirs, allowed_roots);
    }
    if program == "." || program == ".." {
        return Err(ExecError::ExecutableNotFound(program.to_owned()));
    }
    for dir in path_dirs {
        for name in candidate_names(program) {
            let candidate = dir.join(&name);
            let Ok(metadata) = fs::symlink_metadata(&candidate) else {
                continue;
            };
            if metadata.is_dir() {
                continue;
            }
            let Ok(canonical) = fs::canonicalize(&candidate) else {
                continue;
            };
            if !is_executable_file(&canonical) {
                continue;
            }
            if !is_under_any(&canonical, path_dirs) && !is_under_any(&canonical, allowed_roots) {
                return Err(ExecError::ExecutableNotAllowed(
                    canonical.display().to_string(),
                ));
            }
            return Ok(canonical.to_string_lossy().into_owned());
        }
    }
    Err(ExecError::ExecutableNotFound(program.to_owned()))
}

fn resolve_executable_path(
    joined: &Path,
    original: &str,
    path_dirs: &[PathBuf],
    allowed_roots: &[PathBuf],
) -> Result<String, ExecError> {
    let canonical = match fs::canonicalize(joined) {
        Ok(path) => path,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(ExecError::ExecutableNotFound(original.to_owned()));
        }
        Err(_) => {
            return Err(ExecError::ExecutableNotAllowed(original.to_owned()));
        }
    };
    if !is_executable_file(&canonical) {
        return Err(ExecError::ExecutableNotAllowed(
            canonical.display().to_string(),
        ));
    }
    if !is_under_any(&canonical, allowed_roots) && !is_under_any(&canonical, path_dirs) {
        return Err(ExecError::ExecutableNotAllowed(
            canonical.display().to_string(),
        ));
    }
    Ok(canonical.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_temp_dir(label: &str) -> PathBuf {
        let mut dir = std::env::temp_dir();
        let unique = format!(
            "atrium-p2-04-path-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        );
        dir.push(unique);
        fs::create_dir_all(&dir).expect("create test root");
        dir
    }

    fn remove_dir(path: &Path) {
        let _ = fs::remove_dir_all(path);
    }

    #[test]
    fn working_directory_must_stay_under_canonical_allowed_roots() {
        let root = unique_temp_dir("cwd");
        let allowed = root.join("allowed");
        let outside = root.join("outside");
        let nested = allowed.join("nested");
        fs::create_dir_all(&nested).expect("create nested");
        fs::create_dir_all(&outside).expect("create outside");
        let canonical_allowed = fs::canonicalize(&allowed).expect("canonical allowed");
        let roots = vec![canonical_allowed.clone()];

        assert_eq!(
            resolve_working_directory(&nested, &roots).expect("nested cwd"),
            fs::canonicalize(&nested).expect("canonical nested")
        );
        assert_eq!(
            resolve_working_directory(&allowed, &roots).expect("root cwd"),
            canonical_allowed
        );
        let traversal = allowed.join("..").join("outside");
        assert!(matches!(
            resolve_working_directory(&traversal, &roots),
            Err(ExecError::WorkingDirectoryEscape(_))
        ));
        assert!(matches!(
            resolve_working_directory(&outside, &roots),
            Err(ExecError::WorkingDirectoryEscape(_))
        ));
        let file = allowed.join("file.txt");
        fs::write(&file, b"x").expect("write file");
        assert!(matches!(
            resolve_working_directory(&file, &roots),
            Err(ExecError::InvalidWorkingDirectory(_))
        ));
        assert!(matches!(
            resolve_working_directory(&allowed.join("missing"), &roots),
            Err(ExecError::InvalidWorkingDirectory(_))
        ));
        assert!(matches!(
            resolve_working_directory(Path::new(""), &roots),
            Err(ExecError::InvalidWorkingDirectory(_))
        ));
        remove_dir(&root);
    }

    #[cfg(unix)]
    #[test]
    fn working_directory_symlink_escape_is_rejected() {
        let root = unique_temp_dir("cwd-symlink");
        let allowed = root.join("allowed");
        let outside = root.join("outside");
        fs::create_dir_all(&allowed).expect("create allowed");
        fs::create_dir_all(&outside).expect("create outside");
        let link = allowed.join("escape");
        std::os::unix::fs::symlink(&outside, &link).expect("create symlink");
        let roots = vec![fs::canonicalize(&allowed).expect("canonical allowed")];
        assert!(matches!(
            resolve_working_directory(&link, &roots),
            Err(ExecError::WorkingDirectoryEscape(_))
        ));
        remove_dir(&root);
    }

    #[cfg(unix)]
    #[test]
    fn executable_resolution_rejects_traversal_and_symlink_escape() {
        use std::os::unix::fs::PermissionsExt;

        let root = unique_temp_dir("exe");
        let allowed = root.join("allowed");
        let tool_dir = root.join("tools");
        let outside = root.join("outside");
        fs::create_dir_all(&allowed).expect("create allowed");
        fs::create_dir_all(&tool_dir).expect("create tools");
        fs::create_dir_all(&outside).expect("create outside");
        let script = allowed.join("run.sh");
        fs::write(&script, b"#!/bin/sh\necho ok\n").expect("write script");
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).expect("chmod");

        let escaped = outside.join("escape.sh");
        fs::write(&escaped, b"#!/bin/sh\necho no\n").expect("write escaped");
        fs::set_permissions(&escaped, fs::Permissions::from_mode(0o755)).expect("chmod escaped");
        let link = tool_dir.join("escape");
        std::os::unix::fs::symlink(&escaped, &link).expect("create symlink");

        let allowed_roots = vec![fs::canonicalize(&allowed).expect("canonical allowed")];
        let path_dirs = vec![fs::canonicalize(&tool_dir).expect("canonical tools")];

        assert!(resolve_executable("./run.sh", &allowed, &path_dirs, &allowed_roots).is_ok());
        assert!(matches!(
            resolve_executable(
                "./../outside/escape.sh",
                &allowed,
                &path_dirs,
                &allowed_roots
            ),
            Err(ExecError::ExecutableNotAllowed(_))
        ));
        assert!(matches!(
            resolve_executable("escape", &allowed, &path_dirs, &allowed_roots),
            Err(ExecError::ExecutableNotAllowed(_))
        ));
        assert!(matches!(
            resolve_executable("missing-program", &allowed, &path_dirs, &allowed_roots),
            Err(ExecError::ExecutableNotFound(_))
        ));
        remove_dir(&root);
    }
}
