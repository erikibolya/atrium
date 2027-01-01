//! Local admission guard. The worker must stay online to renew leases even if a
//! filesystem fills up. A WSL guest's free space does not describe the VHDX host.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use atrium_contracts::worker::{DiskPressure as Pressure, WorkerDisk};
use serde::{Deserialize, Serialize};

use crate::config::{ConfigError, WorkerConfig};

#[cfg(test)]
#[allow(dead_code)] // The shared HTTP fixture has controls used only by P2-02.
mod guard;
mod host;
#[cfg(all(test, target_os = "linux"))]
mod update_space;
pub use host::run_host;

const GIB: u64 = 1 << 30;
const CLEAN: &str = "ATRIUM_WORKER_DISK_CLEAN_GIB";
const STOP: &str = "ATRIUM_WORKER_DISK_STOP_GIB";
const HOST: &str = "ATRIUM_WORKER_HOST_SPACE_FILE";
const CACHE: &str = "ATRIUM_WORKER_SCCACHE_GIB";
const PORT: &str = "ATRIUM_WORKER_SCCACHE_PORT";

#[derive(Clone, Debug)]
pub(crate) struct Policy {
    #[cfg(test)]
    local_sample: Option<(u64, u64)>,
    #[cfg(target_os = "linux")]
    update_root: Option<PathBuf>,
    clean: u64,
    stop: u64,
    scale_defaults: bool,
    host: Option<PathBuf>,
    pub(crate) cache_gib: u64,
    pub(crate) cache_port: Option<u16>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Sample {
    sampled_at: u64,
    free_bytes: u64,
}

fn host_free(path: &Path) -> io::Result<u64> {
    let metadata = crate::cleanup::cargo::regular(path)?;
    if metadata.len() > 512 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?.take(513).read_to_end(&mut bytes)?;
    let sample: Sample = serde_json::from_slice(&bytes)?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_secs();
    if sample.sampled_at > now + 5 || now.saturating_sub(sample.sampled_at) > 120 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(sample.free_bytes)
}

fn space(path: &Path) -> io::Result<(u64, u64)> {
    let stats = fs2::statvfs(path)?;
    Ok((stats.available_space(), stats.total_space()))
}

// Managed delivery is Linux-only. Pin each directory through statvfs so even
// a concurrent rename cannot substitute a symlink. Before the first install
// the nearest existing parent determines the filesystem for new directories.
#[cfg(target_os = "linux")]
fn update_space(
    root: &Path,
    probe: &impl Fn(&Path) -> io::Result<(u64, u64)>,
) -> io::Result<(u64, u64)> {
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::OpenOptionsExt;
    use std::path::Component;

    let parts = root
        .strip_prefix("/")
        .map_err(|_| io::ErrorKind::InvalidInput)?
        .components();
    if parts.clone().any(|c| !matches!(c, Component::Normal(_))) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut options = fs::File::options();
    options
        .read(true)
        .custom_flags(libc::O_PATH | libc::O_DIRECTORY | libc::O_NOFOLLOW);
    let mut dir = options.open("/")?;
    let fd_path = |file: &fs::File| PathBuf::from(format!("/proc/self/fd/{}", file.as_raw_fd()));
    for part in parts {
        match options.open(fd_path(&dir).join(part)) {
            Ok(child) => dir = child,
            Err(e) if e.kind() == io::ErrorKind::NotFound => break,
            Err(e) => return Err(e),
        }
    }
    probe(&fd_path(&dir))
}

impl Policy {
    pub(crate) fn parse(lookup: &impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let value = |key| {
            lookup(key)
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
        };
        let number = |key, default| {
            value(key).map_or(Ok(default), |raw| {
                raw.parse::<u64>()
                    .ok()
                    .filter(|&n| n <= 1_048_576)
                    .ok_or(ConfigError::InvalidNumber(key))
            })
        };
        let clean = number(CLEAN, 80)?;
        let stop = number(STOP, 40)?;
        if stop == 0 || clean <= stop {
            return Err(ConfigError::InvalidNumber(STOP));
        }
        let host = value(HOST).map(PathBuf::from);
        if host.as_ref().is_some_and(|p| !p.is_absolute()) {
            return Err(ConfigError::InvalidPath(HOST));
        }
        let cache_port = value(PORT)
            .map(|p| {
                p.parse::<u16>()
                    .ok()
                    .filter(|&n| n >= 1024 && n != 4226)
                    .ok_or(ConfigError::InvalidNumber(PORT))
            })
            .transpose()?;
        // for_launch requires a job for every managed release. The launcher
        // removes it on handoff; a root or trusted keys alone don't opt in.
        #[cfg(target_os = "linux")]
        let update_root = value(crate::update::policy::UPDATE_JOB_ENV).and_then(|_| {
            value(crate::update::UPDATE_ROOT_ENV)
                .map(PathBuf::from)
                .or_else(|| {
                    value(crate::config::DATA_DIR_ENV).map(|p| PathBuf::from(p).join("updates"))
                })
        });
        Ok(Self {
            #[cfg(test)]
            local_sample: None,
            #[cfg(target_os = "linux")]
            update_root,
            clean: clean * GIB,
            stop: stop * GIB,
            scale_defaults: value(CLEAN).is_none() && value(STOP).is_none(),
            host,
            cache_gib: number(CACHE, 20)?,
            cache_port,
        })
    }

    fn classify(&self, free: u64, total: Option<u64>) -> Pressure {
        // Avoid permanently parking workers on small native/CI volumes. Explicit
        // settings and a physical host sample always use the requested limits.
        let (clean, stop) = match total {
            Some(size) if self.scale_defaults => {
                (self.clean.min(size / 5), self.stop.min(size / 10))
            }
            _ => (self.clean, self.stop),
        };
        if free < stop || free == 0 {
            Pressure::Stop
        } else if free < clean {
            Pressure::Clean
        } else {
            Pressure::Normal
        }
    }

    pub(crate) fn measure(&self, config: &WorkerConfig) -> WorkerDisk {
        #[cfg(test)]
        if let Some(sample) = self.local_sample {
            return self.measure_with(config, |_| Ok(sample));
        }
        self.measure_with(config, space)
    }

    fn measure_with(
        &self,
        config: &WorkerConfig,
        probe: impl Fn(&Path) -> io::Result<(u64, u64)>,
    ) -> WorkerDisk {
        let mut pressure = Pressure::Normal;
        let mut local = Some(u64::MAX);
        let roots = [
            config.tmp_root(),
            config.worktree_root(),
            config.repo_root(),
            config.data_dir(),
        ];
        let samples = roots.into_iter().map(&probe);
        #[cfg(target_os = "linux")]
        let samples = samples.chain(
            self.update_root
                .iter()
                .map(|root| update_space(root, &probe)),
        );
        for sample in samples {
            if let Ok((free, total)) = sample {
                local = local.map(|min| min.min(free));
                pressure = pressure.max(self.classify(free, Some(total)));
            } else {
                local = None;
                pressure = Pressure::Unavailable;
            }
        }
        let host = self.host.as_deref().and_then(|path| host_free(path).ok());
        if self.host.is_some() {
            pressure =
                pressure.max(host.map_or(Pressure::Unavailable, |free| self.classify(free, None)));
        }
        WorkerDisk {
            pressure,
            local_free_bytes: local,
            host_free_bytes: host,
            host_required: self.host.is_some(),
            cleanup_enabled: config.build_cleanup_enabled(),
            cache_gib: 0,
            removed_bytes: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_use_host_bytes_and_scale_only_on_small_native_volumes() {
        let policy = Policy::parse(&|_| None).unwrap();
        assert_eq!(policy.classify(80 * GIB, None), Pressure::Normal);
        assert_eq!(policy.classify(40 * GIB, None), Pressure::Clean);
        assert_eq!(policy.classify(40 * GIB - 1, None), Pressure::Stop);
        assert_eq!(policy.classify(10 * GIB, Some(40 * GIB)), Pressure::Normal);
        let fixed = Policy::parse(&|k| (k == CLEAN).then(|| "80".into())).unwrap();
        assert_eq!(fixed.classify(10 * GIB, Some(40 * GIB)), Pressure::Stop);
        for (key, bad) in [
            (STOP, "80"),
            (STOP, "0"),
            (CLEAN, "x"),
            (HOST, "relative"),
            (CACHE, "-1"),
            (CLEAN, "18446744073709551615"),
        ] {
            assert!(Policy::parse(&|k| (k == key).then(|| bad.into())).is_err());
        }
    }
}
