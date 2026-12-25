//! Local admission guard. The worker must stay online to renew leases even if a
//! filesystem fills up. A WSL guest's free space does not describe the VHDX host.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use atrium_contracts::worker::{DiskPressure as Pressure, WorkerDisk};
use serde::{Deserialize, Serialize};

use crate::config::{ConfigError, WorkerConfig};

mod host;
pub use host::run_host;

const GIB: u64 = 1 << 30;
const CLEAN: &str = "ATRIUM_WORKER_DISK_CLEAN_GIB";
const STOP: &str = "ATRIUM_WORKER_DISK_STOP_GIB";
const HOST: &str = "ATRIUM_WORKER_HOST_SPACE_FILE";
const CACHE: &str = "ATRIUM_WORKER_SCCACHE_GIB";
const PORT: &str = "ATRIUM_WORKER_SCCACHE_PORT";

#[derive(Clone, Debug)]
pub(crate) struct Policy {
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
        Ok(Self {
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
        let mut pressure = Pressure::Normal;
        let mut local = Some(u64::MAX);
        for root in [
            config.tmp_root(),
            config.worktree_root(),
            config.repo_root(),
            config.data_dir(),
        ] {
            if let Ok(stats) = fs2::statvfs(root) {
                let free = stats.available_space();
                local = local.map(|min| min.min(free));
                pressure = pressure.max(self.classify(free, Some(stats.total_space())));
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
