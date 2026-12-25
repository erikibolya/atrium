//! Host-side half of the guard. The worker only reads the sample. It cannot
//! supply paths, arguments, or trigger host commands through this channel.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::{GIB, Sample};
use crate::cleanup::cargo::{Sweep, directory, regular};
use crate::cleanup::{BuildCleanupReport, DEFAULT_CLEANUP_MAX_ENTRIES};

fn publish(dir: &Path, mirror: Option<&str>, once: bool) -> io::Result<u64> {
    let dest = dir.join("host-space.json");
    match regular(&dest) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        meta => {
            if meta?.len() > 512 {
                return Err(io::ErrorKind::InvalidData.into());
            }
            // Never replace an unrelated file in the operator's directory.
            serde_json::from_reader::<_, Sample>(File::open(&dest)?.take(513))?;
        }
    }
    let free_bytes = fs2::available_space(dir)?;
    let sample = Sample {
        sampled_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_secs(),
        free_bytes,
    };
    let tmp = dir.join(format!(".host-space-{}.tmp", std::process::id()));
    let mut output = File::create_new(&tmp)?;
    let result = output.write_all(&serde_json::to_vec(&sample)?);
    drop(output);
    if let Err(e) = result.and_then(|()| fs::rename(&tmp, &dest)) {
        let _ = fs::remove_file(tmp);
        return Err(e);
    }
    if let Some(name) = mirror
        && let Err(error) = publish_wsl(name, &sample)
    {
        if once {
            return Err(error);
        }
        eprintln!("atrium disk: WSL publication failed: {error}");
    }
    Ok(free_bytes)
}

fn running_wsl(distro: &str) -> io::Result<Option<PathBuf>> {
    let wsl = PathBuf::from(std::env::var_os("SystemRoot").ok_or(io::ErrorKind::NotFound)?)
        .join("System32/wsl.exe");
    let running = Command::new(&wsl)
        .args(["--list", "--running", "--quiet"])
        .output()?;
    Ok((running.status.success()
        && String::from_utf8_lossy(&running.stdout)
            .replace('\0', "")
            .lines()
            .any(|name| name.trim() == distro))
    .then_some(wsl))
}

fn publish_wsl(distro: &str, sample: &Sample) -> io::Result<()> {
    let wsl = running_wsl(distro)?.ok_or_else(|| io::Error::other("WSL distro is not running"))?;
    let mut process = Command::new(wsl)
        .args([
            "-d",
            distro,
            "--cd",
            "~",
            "--exec",
            "/usr/bin/python3",
            "-I",
            "-S",
            "-",
        ])
        .arg(sample.sampled_at.to_string())
        .arg(sample.free_bytes.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let result = process
        .stdin
        .take()
        .ok_or(io::ErrorKind::BrokenPipe)?
        .write_all(include_bytes!("publish_wsl.py"));
    let status = process.wait()?;
    result?;
    if !status.success() {
        return Err(io::Error::other(
            "WSL receiver rejected the sample; check the user's private .atrium-disk directory",
        ));
    }
    Ok(())
}

fn git(path: &Path, args: &[&str]) -> io::Result<Vec<u8>> {
    let output = Command::new("git")
        .current_dir(path)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .args(["-c", "core.fsmonitor=false"])
        .args(args)
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(
            "cannot verify Git worktree or ignore rule",
        ));
    }
    Ok(output.stdout)
}

fn owned_by(repo: &Path, worktree: &Path) -> bool {
    let marker = worktree.join(".git");
    if regular(&marker).is_err() {
        return false;
    }
    let Ok(bytes) = git(
        worktree,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    ) else {
        return false;
    };
    std::str::from_utf8(&bytes).is_ok_and(|common| {
        Path::new(common.trim_end())
            .canonicalize()
            .is_ok_and(|path| path == repo.join(".git"))
    })
}

fn clean_linked(repo: &Path, pressure: bool) -> io::Result<BuildCleanupReport> {
    let root = repo.canonicalize()?;
    let tools = root.join(".tools");
    if !directory(&tools) || !directory(&root.join(".git")) {
        return Err(io::Error::other(
            "expected a main Git checkout with a real .tools directory",
        ));
    }
    let records = git(&root, &["worktree", "list", "--porcelain", "-z"])?;
    let mut report = BuildCleanupReport::default();
    let mut sweep = Sweep::new(DEFAULT_CLEANUP_MAX_ENTRIES, pressure);
    for record in std::str::from_utf8(&records)
        .map_err(io::Error::other)?
        .split("\0\0")
        .take(1024)
    {
        let mut fields = record.split('\0');
        let Some(name) = fields.next().and_then(|f| f.strip_prefix("worktree ")) else {
            continue;
        };
        if fields.any(|f| f.starts_with("locked") || f.starts_with("prunable")) {
            continue;
        }
        let path = Path::new(name);
        if !directory(path) {
            continue;
        }
        let Ok(tree) = path.canonicalize() else {
            continue;
        };
        if tree.parent() != Some(&tools) || !owned_by(&root, &tree) {
            continue;
        }
        for relative in [
            "target",
            "target/repair",
            "target/desktop",
            "apps/desktop/src-tauri/target",
        ] {
            let mut candidate = tree.clone();
            if !relative.split('/').all(|part| {
                candidate.push(part);
                directory(&candidate)
            }) {
                continue;
            }
            if git(&tree, &["ls-files", "-z", "--", relative]).is_ok_and(|files| files.is_empty())
                && git(&tree, &["check-ignore", "-q", "--", relative]).is_ok()
            {
                sweep.target(&candidate, false, &mut report);
            }
        }
    }
    Ok(report)
}

#[derive(Default)]
struct Trim {
    low: Option<u64>,
    last: Option<Instant>,
}

impl Trim {
    // Measure real changes in guest availability independently of the worker.
    // Limit both successful and failed TRIM attempts to once per hour.
    fn due(&mut self, free: u64, now: Instant) -> bool {
        let low = self.low.get_or_insert(free);
        *low = (*low).min(free);
        if free - *low < 4 * GIB
            || self
                .last
                .is_some_and(|t| now.duration_since(t) < Duration::from_secs(3600))
        {
            return false;
        }
        self.last = Some(now);
        *low = free;
        true
    }

    fn observe(&mut self, distro: &str) -> io::Result<()> {
        let Some(wsl) = running_wsl(distro)? else {
            self.low = None;
            return Ok(());
        };
        let stats = Command::new(&wsl)
            .args([
                "-d",
                distro,
                "--exec",
                "/usr/bin/stat",
                "-f",
                "-c",
                "%a %S",
                "/",
            ])
            .output()?;
        let data = std::str::from_utf8(&stats.stdout).map_err(io::Error::other)?;
        let (blocks, size) = data
            .trim()
            .split_once(' ')
            .ok_or(io::ErrorKind::InvalidData)?;
        let free = blocks
            .parse::<u64>()
            .map_err(io::Error::other)?
            .checked_mul(size.parse().map_err(io::Error::other)?)
            .ok_or(io::ErrorKind::InvalidData)?;
        if stats.status.success() && self.due(free, Instant::now()) {
            let trim = Command::new(wsl)
                .args([
                    "-d",
                    distro,
                    "-u",
                    "root",
                    "--exec",
                    "/usr/sbin/fstrim",
                    "/",
                ])
                .output()?;
            if !trim.status.success() {
                self.low = Some(free.saturating_sub(4 * GIB));
                return Err(io::Error::other("WSL root TRIM failed"));
            }
            println!("atrium disk: WSL root TRIM completed");
        }
        Ok(())
    }
}

fn distro_name(name: Option<&String>) -> io::Result<String> {
    name.filter(|s| {
        cfg!(windows)
            && !s.is_empty()
            && !s.starts_with('-')
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    })
    .cloned()
    .ok_or_else(|| io::Error::other("expected a Windows WSL distribution name"))
}

/// Run the opt-in native host sampler, with independent optional cleanup and WSL TRIM.
/// The sample directory must be on the physical volume backing the worker.
///
/// # Errors
/// Rejects invalid options or unsafe output files; fails if the sample cannot be published.
pub fn run_host(args: &[String]) -> io::Result<()> {
    let invalid = || {
        io::Error::other(
            "expected --disk-host DIRECTORY [--repo ROOT] [--publish-wsl DISTRO] [--trim-wsl DISTRO] [--once]",
        )
    };
    let mut args = args.iter();
    let dir = Path::new(args.next().ok_or_else(invalid)?);
    if !dir.is_absolute() || !directory(dir) {
        return Err(invalid());
    }
    let mut once = false;
    let mut repo = None;
    let mut distro = None;
    let mut mirror = None;
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--once" if !once => once = true,
            "--repo" if repo.is_none() => {
                let root = PathBuf::from(args.next().ok_or_else(invalid)?);
                if !root.is_absolute() || !directory(&root) {
                    return Err(invalid());
                }
                repo = Some(root);
            }
            "--trim-wsl" if distro.is_none() => distro = Some(distro_name(args.next())?),
            "--publish-wsl" if mirror.is_none() => mirror = Some(distro_name(args.next())?),
            _ => return Err(invalid()),
        }
    }
    if once && distro.is_some() {
        return Err(invalid());
    }
    // Hold a stable lock across atomic sample replacements and all host sweeps.
    let lock = dir.join("host-space.lock");
    let guard = match File::create_new(&lock) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists && regular(&lock)?.len() == 0 => {
            File::options().read(true).write(true).open(lock)?
        }
        result => result?,
    };
    guard.try_lock().map_err(io::Error::from)?;
    let mut free = publish(dir, mirror.as_deref(), once)?;
    if let Some(name) = distro {
        thread::spawn(move || {
            let mut trim = Trim::default();
            loop {
                if let Err(e) = trim.observe(&name) {
                    eprintln!("atrium disk: WSL observation failed: {e}");
                }
                thread::sleep(Duration::from_secs(60));
            }
        });
    }
    let mut next = Instant::now();
    let mut sweep: Option<thread::JoinHandle<()>> = None;
    let mut previous_low = false;
    loop {
        let low = free < 80 * GIB;
        if let Some(root) = &repo
            && (Instant::now() >= next || low && !previous_low)
            && sweep.as_ref().is_none_or(thread::JoinHandle::is_finished)
        {
            let root = root.clone();
            let clean = move || -> io::Result<()> {
                let report = clean_linked(&root, low)?;
                println!(
                    "atrium disk: removed {} bytes in {} Cargo directories; {} failures",
                    report.bytes_freed,
                    report.removed_cargo_dirs.len(),
                    report.failed.len()
                );
                Ok(())
            };
            if once {
                clean()?;
                publish(dir, mirror.as_deref(), once)?;
            } else {
                sweep = Some(thread::spawn(move || {
                    if let Err(e) = clean() {
                        eprintln!("atrium disk: local cleanup failed: {e}");
                    }
                }));
                next = Instant::now() + Duration::from_secs(if low { 300 } else { 3600 });
            }
        }
        if once {
            return Ok(());
        }
        previous_low = low;
        thread::sleep(Duration::from_secs(30));
        free = publish(dir, mirror.as_deref(), once)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trim_requires_measured_guest_recovery_and_enforces_cooldown() {
        let mut trim = Trim::default();
        let now = Instant::now();
        assert!(!trim.due(400 * GIB, now));
        assert!(!trim.due(380 * GIB, now));
        assert!(!trim.due(383 * GIB, now));
        assert!(trim.due(384 * GIB, now));
        assert!(!trim.due(392 * GIB, now + Duration::from_secs(3599)));
        assert!(trim.due(392 * GIB, now + Duration::from_secs(3600)));
        assert!(!trim.due(392 * GIB, now + Duration::from_secs(7200)));
    }
}
