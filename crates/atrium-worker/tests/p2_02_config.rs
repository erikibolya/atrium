//! P2-02 worker configuration/token-file validation tests (cross-platform plus Unix mode checks).

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use atrium_worker::capacity::{DEFAULT_BUILD_CAPACITY, HARD_CEILING_SESSIONS, HardwareProfile};
use atrium_worker::config::{
    BUILD_CAPACITY_ENV, BUILD_CLEANUP_ENV, CAPABILITY_TAGS_ENV, CAPACITY_ENV, ConfigError,
    DATA_DIR_ENV, DEFAULT_OPENCODE_ACCEPTED_VERSIONS, HEARTBEAT_INTERVAL_ENV, LEASE_TTL_ENV,
    LOG_FILTER_ENV, OPENCODE_ACCEPTED_VERSIONS_ENV, OPENCODE_BIN_ENV, OPENCODE_CONFIG_DIR_ENV,
    OPENCODE_MODEL_ENV, OPENCODE_MODELS_ENV, OPENCODE_SECRET_ENV_ENV, POLL_INTERVAL_ENV,
    REPO_ROOT_ENV, RUNTIME_ENV, SERVER_URL_ENV, TMP_ROOT_ENV, TOKEN_FILE_ENV, TOOLCHAIN_PATH_ENV,
    WORKER_KEY_FILE_NAME, WORKER_NAME_ENV, WORKTREE_ROOT_ENV, WorkerConfig, WorkerRuntimeKind,
    build_commit, token_mode_is_secure, validate_token_mode, worker_version,
};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);
const TEST_TOKEN: &str = "atr_agt_TEST_p202_config_token_0001";

struct TempFixture {
    root: PathBuf,
    token_file: PathBuf,
    data_dir: PathBuf,
    repo_root: PathBuf,
    worktree_root: PathBuf,
    tmp_root: PathBuf,
    toolchain_dir: PathBuf,
}

impl TempFixture {
    fn new(label: &str) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let root = std::env::temp_dir().join(format!(
            "atrium-p202-config-{label}-{}-{id}-{nanos}",
            std::process::id()
        ));
        let toolchain_dir = root.join("toolchain");
        let data_dir = root.join("data");
        let repo_root = root.join("repos");
        let worktree_root = root.join("worktrees");
        let tmp_root = root.join("tmp");
        for dir in [
            &toolchain_dir,
            &data_dir,
            &repo_root,
            &worktree_root,
            &tmp_root,
        ] {
            fs::create_dir_all(dir).expect("create temp dir");
        }
        let token_file = root.join("worker.token");
        fs::write(&token_file, format!("{TEST_TOKEN}\n")).expect("write token");
        set_private_mode(&token_file);
        let root = fs::canonicalize(&root).expect("canonical root");
        Self {
            root,
            token_file,
            data_dir,
            repo_root,
            worktree_root,
            tmp_root,
            toolchain_dir,
        }
    }

    fn base_env(&self, server_url: &str) -> HashMap<String, String> {
        HashMap::from([
            (SERVER_URL_ENV.to_owned(), server_url.to_owned()),
            (WORKER_NAME_ENV.to_owned(), "wsl-worker-test".to_owned()),
            (
                TOKEN_FILE_ENV.to_owned(),
                self.token_file.to_string_lossy().into_owned(),
            ),
            (
                DATA_DIR_ENV.to_owned(),
                self.data_dir.to_string_lossy().into_owned(),
            ),
            (
                REPO_ROOT_ENV.to_owned(),
                self.repo_root.to_string_lossy().into_owned(),
            ),
            (
                WORKTREE_ROOT_ENV.to_owned(),
                self.worktree_root.to_string_lossy().into_owned(),
            ),
            (
                TMP_ROOT_ENV.to_owned(),
                self.tmp_root.to_string_lossy().into_owned(),
            ),
            (
                TOOLCHAIN_PATH_ENV.to_owned(),
                self.toolchain_dir.to_string_lossy().into_owned(),
            ),
            (OPENCODE_BIN_ENV.to_owned(), "missing-opencode".to_owned()),
            (
                OPENCODE_CONFIG_DIR_ENV.to_owned(),
                self.root
                    .join("opencode-config")
                    .to_string_lossy()
                    .into_owned(),
            ),
            (RUNTIME_ENV.to_owned(), "fake".to_owned()),
            (CAPACITY_ENV.to_owned(), "3".to_owned()),
            (POLL_INTERVAL_ENV.to_owned(), "123".to_owned()),
            (HEARTBEAT_INTERVAL_ENV.to_owned(), "456".to_owned()),
            (LEASE_TTL_ENV.to_owned(), "789".to_owned()),
            (LOG_FILTER_ENV.to_owned(), "atrium_worker=debug".to_owned()),
        ])
    }
}

impl Drop for TempFixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[cfg(unix)]
fn set_private_mode(path: &Path) {
    use std::os::unix::fs::PermissionsExt as _;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn set_private_mode(_path: &Path) {}

fn test_hardware_profile() -> HardwareProfile {
    HardwareProfile {
        logical_cores: 16,
        physical_cores: Some(8),
        total_ram_bytes: 32 * 1024 * 1024 * 1024,
        available_ram_bytes: Some(32 * 1024 * 1024 * 1024),
    }
}

fn load(env: &HashMap<String, String>) -> Result<WorkerConfig, ConfigError> {
    WorkerConfig::from_lookup_with_hardware_profile(
        |name| env.get(name).cloned(),
        test_hardware_profile(),
    )
}

fn load_err(env: &HashMap<String, String>) -> ConfigError {
    match load(env) {
        Ok(_) => panic!("expected configuration error"),
        Err(error) => error,
    }
}

#[test]
fn opencode_version_uses_a_private_writable_home_without_the_owner_profile() {
    let fixture = TempFixture::new("probe");
    let mut env = fixture.base_env("http://127.0.0.1:8080");
    let executable = fixture
        .toolchain_dir
        .join(if cfg!(windows) { "probe.cmd" } else { "probe" });
    #[cfg(windows)]
    fs::write(
        &executable,
        concat!(
            "@echo off\r\n",
            "if not defined HOME exit /b 2\r\n",
            "if not defined XDG_DATA_HOME exit /b 3\r\n",
            "if defined ATRIUM_WORKER_TOKEN_FILE exit /b 4\r\n",
            "if defined OPENCODE_CONFIG_DIR exit /b 5\r\n",
            "if not \"%CD%\"==\"%HOME%\" exit /b 6\r\n",
            "echo check > \"%XDG_DATA_HOME%\\probe.log\" || exit /b 7\r\n",
            "echo opencode v2.5.1\r\n"
        ),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::write(
            &executable,
            r#"#!/bin/sh
set -eu
test "$1" = --version
test "$PWD" = "$HOME"
test -z "${ATRIUM_WORKER_TOKEN_FILE:-}${OPENCODE_CONFIG_DIR:-}"
test -d "$XDG_CONFIG_HOME" && test -d "$XDG_STATE_HOME" && test -d "$XDG_CACHE_HOME" || exit 6
echo check > "$XDG_DATA_HOME/probe.log"
echo 'opencode v2.5.1'
"#,
        )
        .unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
    }
    env.insert(
        OPENCODE_BIN_ENV.to_owned(),
        executable.to_string_lossy().into_owned(),
    );
    let config = load(&env).unwrap();
    assert_eq!(config.detected_opencode_version(), "v2.5.1");
    assert_eq!(fs::read_dir(&fixture.tmp_root).unwrap().count(), 0);
}

#[test]
fn config_loads_documented_env_keys_and_persists_stable_worker_key() {
    let fixture = TempFixture::new("load");
    let env = fixture.base_env("http://127.0.0.1:8080/");
    let config = load(&env).expect("valid config");
    assert_eq!(config.server_url(), "http://127.0.0.1:8080");
    assert_eq!(config.worker_name(), "wsl-worker-test");
    assert_eq!(config.token().expose_secret(), TEST_TOKEN);
    assert_eq!(config.data_dir(), fixture.data_dir.as_path());
    assert_eq!(config.repo_root(), fixture.repo_root.as_path());
    assert_eq!(config.worktree_root(), fixture.worktree_root.as_path());
    assert_eq!(config.tmp_root(), fixture.tmp_root.as_path());
    assert_eq!(
        config.toolchain_path(),
        std::slice::from_ref(&fixture.toolchain_dir)
    );
    assert_eq!(config.opencode_bin(), Path::new("missing-opencode"));
    assert_eq!(
        config.opencode_config_dir(),
        Some(fixture.root.join("opencode-config").as_path())
    );
    assert_eq!(config.runtime(), WorkerRuntimeKind::Fake);
    assert_eq!(config.recommended_capacity(), HARD_CEILING_SESSIONS);
    assert_eq!(config.capacity(), 3);
    assert_eq!(config.build_capacity(), DEFAULT_BUILD_CAPACITY);
    assert_eq!(
        config.poll_interval(),
        std::time::Duration::from_millis(123)
    );
    assert_eq!(
        config.heartbeat_interval(),
        std::time::Duration::from_millis(456)
    );
    assert_eq!(config.lease_ttl(), std::time::Duration::from_millis(789));
    assert_eq!(config.log_filter(), "atrium_worker=debug");
    let debug = format!("{config:?}");
    assert!(!debug.contains(TEST_TOKEN));
    assert!(debug.contains("[REDACTED]"));
    assert_eq!(format!("{}", config.token()), "[REDACTED]");

    let first_key = config.load_or_create_worker_key().expect("worker key");
    assert!(first_key.starts_with("wk_"));
    assert!(first_key.len() <= 128);
    let key_path = fixture.data_dir.join(WORKER_KEY_FILE_NAME);
    assert!(key_path.is_file());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = fs::metadata(&key_path)
            .expect("key metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode & 0o077, 0);
    }
    let second = load(&env)
        .expect("reload")
        .load_or_create_worker_key()
        .expect("stable key");
    assert_eq!(first_key, second);
    assert_eq!(
        fs::read_to_string(&key_path).expect("key file").trim(),
        first_key
    );

    // Defaults for roots under data dir and runtime/interval defaults.
    let mut minimal = HashMap::new();
    minimal.insert(
        TOKEN_FILE_ENV.to_owned(),
        fixture.token_file.to_string_lossy().into_owned(),
    );
    minimal.insert(
        DATA_DIR_ENV.to_owned(),
        fixture.data_dir.to_string_lossy().into_owned(),
    );
    minimal.insert(
        TOOLCHAIN_PATH_ENV.to_owned(),
        fixture.toolchain_dir.to_string_lossy().into_owned(),
    );
    let defaults = load(&minimal).expect("minimal config defaults");
    assert_eq!(defaults.server_url(), "http://127.0.0.1:8080");
    assert_eq!(defaults.worker_name(), "atrium-worker");
    assert_eq!(defaults.repo_root(), fixture.data_dir.join("repos"));
    assert_eq!(defaults.worktree_root(), fixture.data_dir.join("worktrees"));
    assert_eq!(defaults.tmp_root(), fixture.data_dir.join("tmp"));
    assert_eq!(defaults.runtime(), WorkerRuntimeKind::Opencode);
    let expected_default_versions: Vec<String> = DEFAULT_OPENCODE_ACCEPTED_VERSIONS
        .iter()
        .map(|version| (*version).to_owned())
        .collect();
    assert_eq!(
        defaults.opencode_accepted_versions(),
        expected_default_versions.as_slice()
    );
    assert_eq!(defaults.opencode_secret_env().len(), 0);
    assert_eq!(defaults.recommended_capacity(), HARD_CEILING_SESSIONS);
    assert_eq!(defaults.capacity(), HARD_CEILING_SESSIONS);
    assert_eq!(defaults.build_capacity(), DEFAULT_BUILD_CAPACITY);
    assert_eq!(
        defaults.detected_opencode_version(),
        "unknown",
        "missing OpenCode binary reports unknown instead of a fabricated version"
    );
}

#[test]
fn config_derives_capacity_from_hardware_clamps_overrides_and_keeps_build_capacity_separate() {
    let fixture = TempFixture::new("capacity");
    let mut env = fixture.base_env("http://127.0.0.1:8080");
    env.remove(CAPACITY_ENV);
    let profile = HardwareProfile {
        logical_cores: 16,
        physical_cores: Some(8),
        total_ram_bytes: 64 * 1024 * 1024 * 1024,
        available_ram_bytes: Some(10 * 1024 * 1024 * 1024),
    };
    let load_with_profile = |env: &HashMap<String, String>| {
        WorkerConfig::from_lookup_with_hardware_profile(
            |name| env.get(name).cloned(),
            profile.clone(),
        )
        .expect("valid config")
    };

    let derived = load_with_profile(&env);
    assert_eq!(derived.recommended_capacity(), 6);
    assert_eq!(derived.capacity(), 6);
    assert_eq!(derived.build_capacity(), DEFAULT_BUILD_CAPACITY);

    env.insert(CAPACITY_ENV.to_owned(), "20".to_owned());
    let widened = load_with_profile(&env);
    assert_eq!(widened.recommended_capacity(), 6);
    assert_eq!(
        widened.capacity(),
        6,
        "override must never widen past the hardware recommendation"
    );

    env.insert(CAPACITY_ENV.to_owned(), "2".to_owned());
    env.insert(BUILD_CAPACITY_ENV.to_owned(), "4".to_owned());
    let narrowed = load_with_profile(&env);
    assert_eq!(narrowed.capacity(), 2);
    assert_eq!(narrowed.build_capacity(), 4);
    assert_eq!(narrowed.recommended_capacity(), 6);
}

#[test]
fn config_parses_build_cleanup_toggle_with_safe_default_and_rejects_invalid_values() {
    let fixture = TempFixture::new("cleanup-config");
    let mut env = fixture.base_env("http://127.0.0.1:8080");
    env.remove(BUILD_CLEANUP_ENV);
    assert!(load(&env).expect("default config").build_cleanup_enabled());
    for value in ["0", "false", "no", "OFF"] {
        env.insert(BUILD_CLEANUP_ENV.to_owned(), value.to_owned());
        assert!(
            !load(&env).expect("disabled config").build_cleanup_enabled(),
            "{value}"
        );
    }
    for value in ["1", "true", "YES", "on"] {
        env.insert(BUILD_CLEANUP_ENV.to_owned(), value.to_owned());
        assert!(
            load(&env).expect("enabled config").build_cleanup_enabled(),
            "{value}"
        );
    }
    env.insert(BUILD_CLEANUP_ENV.to_owned(), "maybe".to_owned());
    assert_eq!(
        load_err(&env),
        ConfigError::InvalidBoolean(BUILD_CLEANUP_ENV)
    );
    let config = load(&{
        let mut env = fixture.base_env("http://127.0.0.1:8080");
        env.remove(BUILD_CLEANUP_ENV);
        env
    })
    .expect("config");
    let cleanup = config.build_cleanup_config();
    assert!(cleanup.enabled);
    assert_eq!(cleanup.worktree_root, fixture.worktree_root);
    assert_eq!(cleanup.tmp_root, fixture.tmp_root);
}

#[test]
fn worker_openai_oauth_excludes_api_keys_and_profile_overrides() {
    let fixture = TempFixture::new("oauth-config");
    let mut env = fixture.base_env("https://atrium.example.test");
    env.insert("ATRIUM_WORKER_OPENAI_OAUTH".to_owned(), "1".into());
    assert!(load(&env).is_err());
    env.insert(RUNTIME_ENV.into(), "opencode".into());
    for key in [
        "OPENAI_API_KEY",
        "OPENCODE_DB",
        "OPENCODE_CONFIG_CONTENT",
        "OPENCODE_AUTH_CONTENT",
        "OPENCODE_SERVER_PASSWORD",
    ] {
        let mut bad = env.clone();
        bad.insert(OPENCODE_SECRET_ENV_ENV.into(), key.into());
        bad.insert(key.into(), "TEST_secret".into());
        assert_eq!(load_err(&bad), ConfigError::InvalidOpencodeSecretEnv);
    }
    env.insert(OPENCODE_SECRET_ENV_ENV.into(), "DEEPSEEK_API_KEY".into());
    env.insert("DEEPSEEK_API_KEY".into(), "TEST_secret".into());
    let config = load(&env).unwrap();
    assert_eq!(config.opencode_secret_env()[0].0, "DEEPSEEK_API_KEY");
    assert!(!format!("{config:?}").contains("TEST_secret"));
}

#[test]
#[allow(clippy::too_many_lines)]
fn config_validation_rejects_missing_and_invalid_values_without_echoing_inputs() {
    let fixture = TempFixture::new("invalid");
    let env = fixture.base_env("http://127.0.0.1:8080");

    let mut no_token = env.clone();
    no_token.remove(TOKEN_FILE_ENV);
    assert_eq!(load_err(&no_token), ConfigError::Missing(TOKEN_FILE_ENV));

    let mut no_data = env.clone();
    no_data.remove(DATA_DIR_ENV);
    assert_eq!(load_err(&no_data), ConfigError::Missing(DATA_DIR_ENV));

    for url in [
        "ftp://127.0.0.1:8080",
        "http://user:TEST_secret@127.0.0.1:8080",
        "http://127.0.0.1:8080?token=TEST_secret",
        "https://127.0.0.1:8080?token=TEST_secret",
        "not-a-url-TEST_secret",
    ] {
        let mut bad = env.clone();
        bad.insert(SERVER_URL_ENV.to_owned(), url.to_owned());
        let error = load(&bad).expect_err("invalid server URL");
        assert!(!error.to_string().contains("TEST_secret"));
    }

    let mut scheme = env.clone();
    scheme.insert(SERVER_URL_ENV.to_owned(), "ftp://127.0.0.1:8080".to_owned());
    assert_eq!(load_err(&scheme), ConfigError::UnsupportedServerScheme);

    let mut https = env.clone();
    https.insert(
        SERVER_URL_ENV.to_owned(),
        "https://atrium.example.test/base/".to_owned(),
    );
    let https_config = load(&https).expect("https URL accepted");
    assert_eq!(
        https_config.server_url(),
        "https://atrium.example.test/base"
    );
    let https_default_port = load(&{
        let mut env = env.clone();
        env.insert(
            SERVER_URL_ENV.to_owned(),
            "https://atrium.example.test".to_owned(),
        );
        env
    })
    .expect("https default port accepted");
    assert_eq!(
        https_default_port.server_url(),
        "https://atrium.example.test"
    );

    let mut relative = env.clone();
    relative.insert(DATA_DIR_ENV.to_owned(), "relative/data".to_owned());
    assert_eq!(load_err(&relative), ConfigError::InvalidPath(DATA_DIR_ENV));

    let mut opencode_env = env.clone();
    opencode_env.insert(
        OPENCODE_ACCEPTED_VERSIONS_ENV.to_owned(),
        "2, 2.1, 0.15".to_owned(),
    );
    opencode_env.insert(
        OPENCODE_SECRET_ENV_ENV.to_owned(),
        "OPENAI_API_KEY, ANTHROPIC_API_KEY, MISSING_PROVIDER_KEY".to_owned(),
    );
    opencode_env.insert(
        "OPENAI_API_KEY".to_owned(),
        "TEST_ConfigProviderSecret_123".to_owned(),
    );
    opencode_env.insert(
        "ANTHROPIC_API_KEY".to_owned(),
        "TEST_ConfigAnthropicSecret_456".to_owned(),
    );
    let opencode_config = load(&opencode_env).expect("opencode env config");
    assert_eq!(
        opencode_config.opencode_accepted_versions(),
        ["2", "2.1", "0.15"]
    );
    assert_eq!(opencode_config.opencode_secret_env().len(), 2);
    assert_eq!(opencode_config.opencode_secret_env()[0].0, "OPENAI_API_KEY");
    assert_eq!(
        opencode_config.opencode_secret_env()[0].1.expose_secret(),
        "TEST_ConfigProviderSecret_123"
    );
    assert_eq!(opencode_config.opencode_models(), None);
    let mut models_env = env.clone();
    models_env.insert(
        OPENCODE_MODELS_ENV.to_owned(),
        "deepseek/deepseek-flash, openai/gpt-6.3-astra#high, deepseek/deepseek-flash".to_owned(),
    );
    let advertised = load(&models_env).expect("model catalog config");
    assert_eq!(
        advertised.opencode_models(),
        Some(
            [
                "deepseek/deepseek-flash".to_owned(),
                "openai/gpt-6.3-astra#high".to_owned(),
            ]
            .as_slice()
        )
    );
    let mut bad_models = env.clone();
    bad_models.insert(OPENCODE_MODELS_ENV.to_owned(), "not-a-model".to_owned());
    assert_eq!(load_err(&bad_models), ConfigError::InvalidOpencodeModels);
    let mut secret_models = env.clone();
    secret_models.insert(
        OPENCODE_MODELS_ENV.to_owned(),
        "https://user:TEST_secret@example.test/openai/gpt".to_owned(),
    );
    let error = load(&secret_models).expect_err("credential-bearing model catalog");
    assert_eq!(error, ConfigError::InvalidOpencodeModels);
    assert!(!error.to_string().contains("TEST_secret"));
    let debug = format!("{opencode_config:?}");
    assert!(debug.contains("OPENAI_API_KEY"));
    assert!(!debug.contains("TEST_ConfigProviderSecret_123"));
    assert!(!debug.contains("TEST_ConfigAnthropicSecret_456"));

    let mut runtime = env.clone();
    runtime.insert(RUNTIME_ENV.to_owned(), "bogus".to_owned());
    assert_eq!(load_err(&runtime), ConfigError::InvalidRuntime);

    let mut bad_versions = env.clone();
    bad_versions.insert(
        OPENCODE_ACCEPTED_VERSIONS_ENV.to_owned(),
        "2, bad version".to_owned(),
    );
    assert_eq!(
        load_err(&bad_versions),
        ConfigError::InvalidOpencodeAcceptedVersions
    );
    let mut empty_versions = env.clone();
    empty_versions.insert(OPENCODE_ACCEPTED_VERSIONS_ENV.to_owned(), " , ".to_owned());
    assert_eq!(
        load_err(&empty_versions),
        ConfigError::InvalidOpencodeAcceptedVersions
    );
    let mut catalog = env.clone();
    catalog.insert(
        OPENCODE_MODELS_ENV.to_owned(),
        "anthropic/claude-opus-4, openai/gpt-5#high anthropic/claude-opus-4".to_owned(),
    );
    let model_config = load(&catalog).expect("opencode models config");
    assert_eq!(
        model_config
            .opencode_models()
            .expect("explicit model catalog"),
        ["anthropic/claude-opus-4", "openai/gpt-5#high"]
    );
    let mut bad_models = env.clone();
    bad_models.insert(
        OPENCODE_MODELS_ENV.to_owned(),
        "missing-provider".to_owned(),
    );
    assert_eq!(load_err(&bad_models), ConfigError::InvalidOpencodeModels);
    let mut bad_secret_key = env.clone();
    bad_secret_key.insert(
        OPENCODE_SECRET_ENV_ENV.to_owned(),
        "OPENAI_API_KEY ATRIUM_WORKER_TOKEN".to_owned(),
    );
    assert_eq!(
        load_err(&bad_secret_key),
        ConfigError::InvalidOpencodeSecretEnv
    );

    for value in ["0", "65", "1025", "not-a-number"] {
        let mut capacity = env.clone();
        capacity.insert(CAPACITY_ENV.to_owned(), value.to_owned());
        assert_eq!(
            load_err(&capacity),
            ConfigError::InvalidNumber(CAPACITY_ENV)
        );
    }
    for value in ["0", "13", "not-a-number"] {
        let mut build_capacity = env.clone();
        build_capacity.insert(BUILD_CAPACITY_ENV.to_owned(), value.to_owned());
        assert_eq!(
            load_err(&build_capacity),
            ConfigError::InvalidNumber(BUILD_CAPACITY_ENV)
        );
    }
    let mut poll = env.clone();
    poll.insert(POLL_INTERVAL_ENV.to_owned(), "0".to_owned());
    assert_eq!(
        load_err(&poll),
        ConfigError::InvalidNumber(POLL_INTERVAL_ENV)
    );

    let mut empty_toolchain = env.clone();
    empty_toolchain.insert(TOOLCHAIN_PATH_ENV.to_owned(), "bad\0path".to_owned());
    assert_eq!(
        load_err(&empty_toolchain),
        ConfigError::InvalidPath(TOOLCHAIN_PATH_ENV)
    );

    let missing_token = fixture.root.join("missing.token");
    let mut missing = env.clone();
    missing.insert(
        TOKEN_FILE_ENV.to_owned(),
        missing_token.to_string_lossy().into_owned(),
    );
    assert_eq!(load_err(&missing), ConfigError::TokenFileUnreadable);
}

#[test]
fn token_file_permissions_and_format_are_enforced_without_leaking_secrets() {
    assert!(token_mode_is_secure(0o600));
    assert!(token_mode_is_secure(0o400));
    assert!(!token_mode_is_secure(0o640));
    assert!(!token_mode_is_secure(0o644));
    assert!(!token_mode_is_secure(0o660));
    assert!(!token_mode_is_secure(0o604));
    assert_eq!(validate_token_mode(0o600), Ok(()));
    assert_eq!(validate_token_mode(0o400), Ok(()));
    assert_eq!(
        validate_token_mode(0o644),
        Err(ConfigError::InsecureTokenPermissions)
    );

    let fixture = TempFixture::new("token");
    let env = fixture.base_env("http://127.0.0.1:8080");

    fs::write(&fixture.token_file, "  \n").expect("empty token");
    set_private_mode(&fixture.token_file);
    assert_eq!(load_err(&env), ConfigError::TokenFileEmpty);

    fs::write(&fixture.token_file, "atr_pat_TEST_wrong_prefix_0001\n").expect("wrong prefix");
    set_private_mode(&fixture.token_file);
    assert_eq!(load_err(&env), ConfigError::InvalidTokenFormat);

    fs::write(&fixture.token_file, format!("{TEST_TOKEN}\nsecond-line\n"))
        .expect("multiline token");
    set_private_mode(&fixture.token_file);
    assert_eq!(load_err(&env), ConfigError::InvalidTokenFormat);

    fs::write(&fixture.token_file, format!("{TEST_TOKEN}\n")).expect("valid token");
    set_private_mode(&fixture.token_file);
    assert!(load(&env).is_ok());

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&fixture.token_file, fs::Permissions::from_mode(0o644))
            .expect("chmod 644");
        let error = load(&env).expect_err("group/world readable token rejected");
        assert_eq!(error, ConfigError::InsecureTokenPermissions);
        let debug = format!("{error:?}");
        let display = error.to_string();
        assert!(!debug.contains(TEST_TOKEN));
        assert!(!display.contains(TEST_TOKEN));
        fs::set_permissions(&fixture.token_file, fs::Permissions::from_mode(0o400))
            .expect("chmod 400");
        assert!(load(&env).is_ok());

        let link = fixture.root.join("worker-link.token");
        std::os::unix::fs::symlink(&fixture.token_file, &link).expect("symlink");
        let mut symlink_env = env.clone();
        symlink_env.insert(
            TOKEN_FILE_ENV.to_owned(),
            link.to_string_lossy().into_owned(),
        );
        assert_eq!(load_err(&symlink_env), ConfigError::TokenFileSymlink);
    }

    let dir = fixture.root.join("token-dir");
    fs::create_dir_all(&dir).expect("token dir");
    let mut dir_env = env.clone();
    dir_env.insert(
        TOKEN_FILE_ENV.to_owned(),
        dir.to_string_lossy().into_owned(),
    );
    assert_eq!(load_err(&dir_env), ConfigError::TokenFileNotRegular);
}

#[test]
fn opencode_default_model_rejects_invalid_and_credential_values_without_echo() {
    let fixture = TempFixture::new("model");
    let env = fixture.base_env("http://127.0.0.1:8080");

    let mut canonical_env = env.clone();
    canonical_env.insert(
        OPENCODE_MODEL_ENV.to_owned(),
        " acme / model-family #high ".to_owned(),
    );
    let config = load(&canonical_env).expect("valid model reference");
    assert_eq!(
        config.opencode_default_model(),
        Some("acme/model-family#high")
    );
    let debug = format!("{config:?}");
    assert!(debug.contains("acme/model-family#high"));
    assert!(!debug.contains(TEST_TOKEN));

    let secret_cases = [
        (
            "https://alice:hunter2@models.example.test/openai/gpt",
            "hunter2",
        ),
        (
            "openai/gpt-6.3-astra?api_key=TEST_ATS03_CREDENTIAL",
            "TEST_ATS03_CREDENTIAL",
        ),
        (
            "openai/gpt-6.3-astra%3Fapi_key%3DTEST_ATS03_CREDENTIAL",
            "TEST_ATS03_CREDENTIAL",
        ),
        (
            "openai/sk-1234567890abcdefghijklmnopqrstuv",
            "sk-1234567890abcdefghijklmnopqrstuv",
        ),
        ("sk-1234567890abcdefghijklmnopqrstuv", "sk-1234567890"),
    ];
    for (value, secret) in secret_cases {
        let mut invalid = env.clone();
        invalid.insert(OPENCODE_MODEL_ENV.to_owned(), value.to_owned());
        let error = load(&invalid).expect_err("credential-bearing model must be rejected");
        assert_eq!(error, ConfigError::InvalidOpencodeModel);
        let diagnostics = format!("{error:?} {error}");
        assert!(
            !diagnostics.contains(secret),
            "invalid model value leaked into diagnostics: {diagnostics}"
        );
        assert!(
            !diagnostics.contains(value),
            "invalid model value echoed in diagnostics: {diagnostics}"
        );
    }

    for value in [
        "missing-provider",
        "openai/",
        "/gpt",
        "openai/gpt 4",
        "openai/gpt#bad variant",
        "openai/gpt#high#extra",
    ] {
        let mut invalid = env.clone();
        invalid.insert(OPENCODE_MODEL_ENV.to_owned(), value.to_owned());
        assert_eq!(
            load(&invalid).expect_err("malformed model must be rejected"),
            ConfigError::InvalidOpencodeModel
        );
    }
}

#[test]
fn opencode_advertised_models_use_credential_safe_validation_without_echo() {
    let fixture = TempFixture::new("advertised-models");
    let env = fixture.base_env("http://127.0.0.1:8080");

    let secret_cases = [
        "https://alice:hunter2@models.example.test/openai/gpt",
        "openai/gpt-6.3-astra?api_key=TEST_ATS05_CREDENTIAL",
        "openai/gpt-6.3-astra%3Fapi_key%3DTEST_ATS05_CREDENTIAL",
        "openai/sk-1234567890abcdefghijklmnopqrstuv",
        "sk-1234567890abcdefghijklmnopqrstuv",
    ];
    for value in secret_cases {
        let mut invalid = env.clone();
        invalid.insert(OPENCODE_MODELS_ENV.to_owned(), value.to_owned());
        let error = load(&invalid).expect_err("credential-bearing advertisement must be rejected");
        assert_eq!(error, ConfigError::InvalidOpencodeModels);
        let diagnostics = format!("{error:?} {error}");
        assert!(
            !diagnostics.contains(value),
            "advertised model value echoed in diagnostics: {diagnostics}"
        );
        assert!(
            !diagnostics.contains("TEST_ATS05_CREDENTIAL")
                && !diagnostics.contains("hunter2")
                && !diagnostics.contains("sk-1234567890abcdefghijklmnopqrstuv"),
            "advertised credential leaked into diagnostics: {diagnostics}"
        );
    }

    for value in [
        "missing-provider",
        "openai/",
        "/gpt",
        "openai/gpt 4",
        "openai/gpt#bad variant",
        "openai/gpt#high#extra",
    ] {
        let mut invalid = env.clone();
        invalid.insert(OPENCODE_MODELS_ENV.to_owned(), value.to_owned());
        assert_eq!(
            load(&invalid).expect_err("malformed advertisement must be rejected"),
            ConfigError::InvalidOpencodeModels
        );
    }
}

#[test]
fn build_commit_reports_unknown_when_compile_time_metadata_is_absent() {
    let commit = build_commit();
    assert_ne!(commit, "");
    assert_ne!(worker_version(), "");
    let expected_compile_time = option_env!("ATRIUM_BUILD_COMMIT")
        .map(str::trim)
        .filter(|value| !value.is_empty());
    match expected_compile_time {
        Some(commit) => assert_eq!(build_commit(), commit),
        None => assert_eq!(build_commit(), "unknown"),
    }
}

#[test]
fn worker_binary_help_version_and_check_config_exit_codes() {
    let binary = env!("CARGO_BIN_EXE_atrium-worker");
    let help = Command::new(binary).arg("--help").output().expect("help");
    assert!(help.status.success());
    let help_text = String::from_utf8_lossy(&help.stdout);
    assert!(help_text.contains("atrium-worker"));
    assert!(help_text.contains("ATRIUM_WORKER_TOKEN_FILE"));

    let version = Command::new(binary)
        .arg("--version")
        .output()
        .expect("version");
    assert!(version.status.success());
    let version_text = String::from_utf8_lossy(&version.stdout);
    assert!(version_text.contains(worker_version()));
    assert!(version_text.contains(&build_commit()));

    let fixture = TempFixture::new("binary");
    let missing_env = Command::new(binary)
        .arg("--check-config")
        .env_clear()
        .output()
        .expect("missing config");
    assert_eq!(missing_env.status.code(), Some(3));
    let stderr = String::from_utf8_lossy(&missing_env.stderr);
    assert!(stderr.contains("configuration error"));
    assert!(!stderr.contains(TEST_TOKEN));

    let mut command = Command::new(binary);
    command.arg("--check-config");
    for (key, value) in fixture.base_env("http://127.0.0.1:8080") {
        command.env(key, value);
    }
    let checked = command.output().expect("check-config");
    assert!(
        checked.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&checked.stderr)
    );
    let stdout = String::from_utf8_lossy(&checked.stdout);
    assert!(stdout.contains("configuration ok"));
    assert!(stdout.contains("capacity="));
    assert!(stdout.contains("build_capacity="));
    assert!(!stdout.contains(TEST_TOKEN));
    assert!(!String::from_utf8_lossy(&checked.stderr).contains(TEST_TOKEN));

    let unknown = Command::new(binary).arg("--bogus").output().expect("bogus");
    assert_eq!(unknown.status.code(), Some(2));
}

#[test]
fn config_parses_capability_tags_normalizes_dedupes_and_rejects_invalid() {
    let fixture = TempFixture::new("capability-tags");
    let mut env = fixture.base_env("http://127.0.0.1:8080");
    env.insert(
        CAPABILITY_TAGS_ENV.to_owned(),
        "Playwright, team:e2e, OS:LINUX, playwright".to_owned(),
    );
    let config = load(&env).expect("valid capability tags");
    assert_eq!(
        config.capability_tags(),
        &[
            "playwright".to_owned(),
            "team:e2e".to_owned(),
            "os:linux".to_owned()
        ]
    );
    assert!(format!("{config:?}").contains("playwright"));

    env.insert(CAPABILITY_TAGS_ENV.to_owned(), "bad!tag".to_owned());
    assert_eq!(load_err(&env), ConfigError::InvalidCapabilityTags);
    env.insert(CAPABILITY_TAGS_ENV.to_owned(), "_leading".to_owned());
    assert_eq!(load_err(&env), ConfigError::InvalidCapabilityTags);
}
