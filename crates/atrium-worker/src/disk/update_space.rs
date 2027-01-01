use super::*;
use crate::config::{DATA_DIR_ENV, TOKEN_FILE_ENV};
use crate::update::policy::{UPDATE_JOB_ENV, UPDATE_ROOT_ENV};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt, symlink};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        // Resolve system temp aliases before deliberately testing linked ancestors.
        let path = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("disk-test-{}", getrandom::u64().unwrap()));
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        let token = path.join("token");
        fs::write(&token, "atr_agt_test").unwrap();
        fs::set_permissions(token, fs::Permissions::from_mode(0o600)).unwrap();
        Self(path)
    }

    fn config(&self, enabled: bool, root: Option<&Path>) -> WorkerConfig {
        let config = WorkerConfig::from_lookup(|key| match key {
            TOKEN_FILE_ENV => Some(self.0.join("token").display().to_string()),
            DATA_DIR_ENV => Some(self.0.join("data").display().to_string()),
            UPDATE_JOB_ENV if enabled => Some("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e0d".into()),
            UPDATE_ROOT_ENV => root.map(|p| p.display().to_string()),
            _ => None,
        })
        .unwrap();
        config.ensure_directories().unwrap();
        config
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn separate_update_volume_uses_local_minimum_and_per_volume_thresholds() {
    let tmp = Scratch::new();
    let mount = tmp.0.join("volume");
    fs::create_dir(&mount).unwrap();
    let root = mount.join("new/updates");
    let config = tmp.config(true, Some(&root));
    let fixed = Policy {
        scale_defaults: false,
        ..config.disk.clone()
    };
    for (policy, free, expected) in [
        (&config.disk, 8, Pressure::Normal),
        (&config.disk, 4, Pressure::Clean),
        (&config.disk, 3, Pressure::Stop),
        (&fixed, 8, Pressure::Stop),
    ] {
        let disk = policy.measure_with(&config, |path| {
            if path.canonicalize()? == mount {
                Ok((free * GIB, 40 * GIB))
            } else {
                Ok((100 * GIB, 500 * GIB))
            }
        });
        assert_eq!(disk.local_free_bytes, Some(free * GIB));
        assert_eq!(disk.pressure, expected);
    }
    assert!(!mount.join("new").exists());
}

#[test]
fn update_space_rejects_linked_ancestor_only_for_enabled_delivery() {
    let tmp = Scratch::new();
    let link = tmp.0.join("linked");
    symlink(&tmp.0, &link).unwrap();
    let root = link.join("missing");
    let disabled = tmp.config(false, Some(&root));
    assert!(disabled.disk.measure(&disabled).local_free_bytes.is_some());
    let enabled = tmp.config(true, Some(&root));
    let disk = enabled.disk.measure(&enabled);
    assert_eq!(disk.pressure, Pressure::Unavailable);
    assert_eq!(disk.local_free_bytes, None);
    assert!(!tmp.0.join("missing").exists());
}

#[test]
fn first_install_measures_existing_parent_without_creating_directories() {
    let tmp = Scratch::new();
    let root = tmp.0.join("new/updates");
    let config = tmp.config(true, Some(&root));
    assert!(config.disk.measure(&config).local_free_bytes.is_some());
    assert!(!tmp.0.join("new").exists());
    fs::write(tmp.0.join("new"), "obstruction").unwrap();
    assert_eq!(config.disk.measure(&config).pressure, Pressure::Unavailable);
}

#[test]
fn default_update_root_is_checked_again_after_first_install() {
    let tmp = Scratch::new();
    let config = tmp.config(true, None);
    let root = config.data_dir().join("updates");
    assert!(config.disk.measure(&config).local_free_bytes.is_some());
    symlink(tmp.0.join("missing"), &root).unwrap();
    assert_eq!(config.disk.measure(&config).pressure, Pressure::Unavailable);
    fs::remove_file(&root).unwrap();
    fs::create_dir(root).unwrap();
    assert!(config.disk.measure(&config).local_free_bytes.is_some());
}
