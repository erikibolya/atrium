//! P2-04 real-process runner tests (cross-platform subset; Unix containment lives in
//! `p2_04_unix.rs`).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use atrium_worker::exec::{
    CancelToken, CommandRunner, CommandSpec, DirectProcessSandbox, ExecError, ExecPolicy,
    ExecPolicyBuilder, LaunchSpec, OutputCaps, OutputRedactor, RunOptions, SandboxCapabilityReport,
    SandboxLauncher, SandboxPlan, SandboxProfile, StreamChunk, TRUNCATION_MARKER,
};

static NEXT_TEST_ID: AtomicU64 = AtomicU64::new(0);

struct TestEnv {
    root: PathBuf,
    allowed: PathBuf,
    run_root: PathBuf,
    outside: PathBuf,
}

impl TestEnv {
    fn new(label: &str) -> Self {
        let id = NEXT_TEST_ID.fetch_add(1, Ordering::SeqCst);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let root = std::env::temp_dir().join(format!(
            "atrium-p2-04-{label}-{}-{id}-{nanos}",
            std::process::id()
        ));
        let allowed = root.join("allowed");
        let run_root = allowed.join("run");
        let outside = root.join("outside");
        fs::create_dir_all(&run_root).expect("create test dirs");
        fs::create_dir_all(&outside).expect("create outside dir");
        let root = fs::canonicalize(&root).expect("canonical root");
        let allowed = fs::canonicalize(&allowed).expect("canonical allowed");
        let run_root = fs::canonicalize(&run_root).expect("canonical run root");
        let outside = fs::canonicalize(&outside).expect("canonical outside");
        Self {
            root,
            allowed,
            run_root,
            outside,
        }
    }

    fn policy_builder(&self) -> ExecPolicyBuilder {
        ExecPolicy::builder()
            .allowed_root(&self.allowed)
            .run_root(&self.run_root)
            .path_dir(tool_dir())
    }

    fn policy(&self) -> ExecPolicy {
        self.policy_builder().build().expect("test policy")
    }

    fn runner(&self) -> CommandRunner {
        CommandRunner::with_direct_sandbox(self.policy())
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn tool_dir() -> PathBuf {
    if cfg!(windows) {
        let system_root = std::env::var_os("SystemRoot")
            .map_or_else(|| PathBuf::from("C:\\Windows"), PathBuf::from);
        system_root.join("System32")
    } else {
        let bin = PathBuf::from("/bin");
        if bin.is_dir() {
            bin
        } else {
            PathBuf::from("/usr/bin")
        }
    }
}

fn direct_shell(script: &str) -> CommandSpec {
    if cfg!(windows) {
        CommandSpec::direct("cmd.exe", ["/C", script])
    } else {
        CommandSpec::direct("sh", ["-c", script])
    }
}

fn shell_mode(script: &str) -> CommandSpec {
    CommandSpec::shell(script)
}

#[test]
fn direct_command_captures_status_duration_and_output() {
    let env = TestEnv::new("basic");
    let runner = env.runner();
    let script = if cfg!(windows) {
        "echo out-line & echo err-line 1>&2 & exit 7"
    } else {
        "printf 'out-line\\n'; printf 'err-line\\n' >&2; exit 7"
    };
    let spec = direct_shell(script)
        .cwd(&env.allowed)
        .timeout(Duration::from_secs(10));
    let result = runner
        .run_blocking(&spec, &RunOptions::new())
        .expect("run command");
    assert_eq!(result.exit.code, Some(7));
    assert_eq!(result.exit.signal, None);
    assert!(!result.exit.success);
    assert!(!result.timed_out);
    assert!(!result.cancelled);
    assert!(!result.success());
    assert!(result.duration > Duration::ZERO);
    assert!(result.stdout.text.contains("out-line"));
    assert!(result.stderr.text.contains("err-line"));
    assert!(result.stdout.bytes_total >= 8);
    assert!(result.stderr.bytes_total >= 8);
    assert!(!result.stdout.truncated);
    assert!(!result.stderr.truncated);
    assert_eq!(result.stdout.bytes_captured, result.stdout.text.len());
}

#[test]
fn shell_mode_executes_script_and_success_is_reported() {
    let env = TestEnv::new("shell");
    let runner = env.runner();
    let script = if cfg!(windows) {
        "echo shell-ok"
    } else {
        "printf 'shell-ok\\n'"
    };
    let spec = shell_mode(script)
        .cwd(&env.allowed)
        .timeout(Duration::from_secs(10));
    let result = runner
        .run_blocking(&spec, &RunOptions::new())
        .expect("run shell mode");
    assert!(result.success());
    assert_eq!(result.exit.code, Some(0));
    assert_eq!(result.exit.signal, None);
    assert!(result.stdout.text.contains("shell-ok"));
}

#[cfg(unix)]
#[test]
fn direct_args_are_not_interpreted_by_a_shell() {
    let env = TestEnv::new("args");
    let runner = env.runner();
    // Explicitly run sh with -c, but pass the payload as a positional argument. Direct mode must
    // preserve it literally without interpolating or executing the embedded command.
    let spec = CommandSpec::direct(
        "sh",
        ["-c", "printf '%s' \"$1\"", "sh", "literal; printf INJECTED"],
    )
    .cwd(&env.allowed)
    .timeout(Duration::from_secs(10));
    let result = runner
        .run_blocking(&spec, &RunOptions::new())
        .expect("run direct args");
    assert!(result.success());
    assert_eq!(result.stdout.text, "literal; printf INJECTED");
    assert!(!result.stdout.text.contains("INJECTED\n"));
}

#[test]
fn spawn_and_resolution_failures_are_typed_infrastructure_errors() {
    let env = TestEnv::new("errors");
    let runner = env.runner();

    // Force a missing bare executable with a dedicated spec.
    let missing_spec = CommandSpec::direct("atrium-missing-binary-xyz", Vec::<String>::new())
        .cwd(&env.allowed)
        .timeout(Duration::from_secs(5));
    let error = runner
        .run_blocking(&missing_spec, &RunOptions::new())
        .expect_err("missing executable");
    assert!(
        matches!(error, ExecError::ExecutableNotFound(_)),
        "{error:?}"
    );
    assert!(error.is_infrastructure());
    assert!(error.failure_reason().is_infrastructure());

    let missing_abs = CommandSpec::direct(
        env.allowed
            .join("missing-abs")
            .to_string_lossy()
            .into_owned(),
        Vec::<String>::new(),
    )
    .cwd(&env.allowed)
    .timeout(Duration::from_secs(5));
    let error = runner
        .run_blocking(&missing_abs, &RunOptions::new())
        .expect_err("missing absolute executable");
    assert!(
        matches!(error, ExecError::ExecutableNotFound(_)),
        "{error:?}"
    );

    // An absolute executable outside allowed roots and PATH allowlist is rejected.
    let restricted_policy = ExecPolicy::builder()
        .allowed_root(&env.allowed)
        .run_root(&env.run_root)
        .build()
        .expect("restricted policy");
    let restricted_runner = CommandRunner::with_direct_sandbox(restricted_policy);
    let system_shell = if cfg!(windows) {
        tool_dir().join("cmd.exe")
    } else {
        PathBuf::from("/bin/sh")
    };
    let outside_spec = CommandSpec::direct(
        system_shell.to_string_lossy().into_owned(),
        Vec::<String>::new(),
    )
    .cwd(&env.allowed)
    .timeout(Duration::from_secs(5));
    let error = restricted_runner
        .run_blocking(&outside_spec, &RunOptions::new())
        .expect_err("outside executable");
    assert!(
        matches!(error, ExecError::ExecutableNotAllowed(_)),
        "{error:?}"
    );

    // Missing working directory is typed too.
    let no_cwd = CommandSpec::direct("sh", ["-c", "true"]).timeout(Duration::from_secs(5));
    let error = runner
        .run_blocking(&no_cwd, &RunOptions::new())
        .expect_err("missing cwd");
    assert!(matches!(error, ExecError::InvalidWorkingDirectory(_)));

    let nul_spec = CommandSpec::direct("sh", ["-c", "true", "bad\0arg"])
        .cwd(&env.allowed)
        .timeout(Duration::from_secs(5));
    let error = runner
        .run_blocking(&nul_spec, &RunOptions::new())
        .expect_err("NUL arg rejected");
    assert!(matches!(error, ExecError::InvalidArgument(_)));
    let nul_script = CommandSpec::shell("echo bad\0script")
        .cwd(&env.allowed)
        .timeout(Duration::from_secs(5));
    let error = runner
        .run_blocking(&nul_script, &RunOptions::new())
        .expect_err("NUL script rejected");
    assert!(matches!(error, ExecError::InvalidArgument(_)));

    let zero_chunk = direct_shell("true")
        .cwd(&env.allowed)
        .output_caps(OutputCaps::per_stream(16).with_stream_chunk_bytes(0))
        .timeout(Duration::from_secs(5));
    let error = runner
        .run_blocking(&zero_chunk, &RunOptions::new())
        .expect_err("zero chunk rejected");
    assert!(matches!(error, ExecError::InvalidPolicy(_)));
}

#[test]
fn working_directory_traversal_and_outside_roots_are_rejected() {
    let env = TestEnv::new("cwd");
    let runner = env.runner();
    let traversal = env.allowed.join("..").join("outside");
    let spec = direct_shell("echo nope")
        .cwd(&traversal)
        .timeout(Duration::from_secs(5));
    let error = runner
        .run_blocking(&spec, &RunOptions::new())
        .expect_err("traversal cwd");
    assert!(
        matches!(error, ExecError::WorkingDirectoryEscape(_)),
        "{error:?}"
    );

    let outside = direct_shell("echo nope")
        .cwd(&env.outside)
        .timeout(Duration::from_secs(5));
    let error = runner
        .run_blocking(&outside, &RunOptions::new())
        .expect_err("outside cwd");
    assert!(
        matches!(error, ExecError::WorkingDirectoryEscape(_)),
        "{error:?}"
    );

    let missing = direct_shell("echo nope")
        .cwd(env.allowed.join("does-not-exist"))
        .timeout(Duration::from_secs(5));
    let error = runner
        .run_blocking(&missing, &RunOptions::new())
        .expect_err("missing cwd");
    assert!(matches!(error, ExecError::InvalidWorkingDirectory(_)));
}

#[cfg(unix)]
#[test]
fn symlink_working_directory_escape_is_rejected() {
    let env = TestEnv::new("cwd-symlink");
    let link = env.allowed.join("escape");
    std::os::unix::fs::symlink(&env.outside, &link).expect("create symlink");
    let runner = env.runner();
    let spec = direct_shell("echo nope")
        .cwd(&link)
        .timeout(Duration::from_secs(5));
    let error = runner
        .run_blocking(&spec, &RunOptions::new())
        .expect_err("symlink escape");
    assert!(
        matches!(error, ExecError::WorkingDirectoryEscape(_)),
        "{error:?}"
    );
}

#[test]
fn output_caps_truncate_streams_with_deterministic_marker_and_byte_counts() {
    let env = TestEnv::new("caps");
    let runner = env.runner();
    let script = if cfg!(windows) {
        "echo 0123456789abcdefghijklmnopqrstuvwxyz& echo err-0123456789abcdefghijklmnopqrstuvwxyz 1>&2"
    } else {
        "printf '0123456789abcdefghijklmnopqrstuvwxyz'; printf 'err-0123456789abcdefghijklmnopqrstuvwxyz' >&2"
    };
    let caps = OutputCaps::new(20, 20);
    let spec = direct_shell(script)
        .cwd(&env.allowed)
        .timeout(Duration::from_secs(10))
        .output_caps(caps);
    let result = runner
        .run_blocking(&spec, &RunOptions::new())
        .expect("run caps");
    assert!(result.success());
    assert!(result.stdout.truncated);
    assert!(result.stderr.truncated);
    assert_eq!(result.stdout.bytes_captured, 20);
    assert_eq!(result.stderr.bytes_captured, 20);
    assert!(result.stdout.bytes_captured <= 20);
    assert!(result.stderr.bytes_captured <= 20);
    assert_eq!(result.stdout.text, format!("01234567{TRUNCATION_MARKER}"));
    assert_eq!(result.stderr.text, format!("err-0123{TRUNCATION_MARKER}"));
    assert!(result.stdout.bytes_total >= 36);
    assert!(result.stderr.bytes_total >= 40);
    assert_eq!(result.stdout.bytes_captured, result.stdout.text.len());
    assert_eq!(result.stderr.bytes_captured, result.stderr.text.len());
}

#[test]
fn combined_total_cap_allocates_stdout_then_stderr_deterministically() {
    let env = TestEnv::new("total-cap");
    let runner = env.runner();
    let script = if cfg!(windows) {
        "echo 0123456789abcdefghijklmnopqrstuvwxyz& echo err-0123456789abcdefghijklmnopqrstuvwxyz 1>&2"
    } else {
        "printf '0123456789abcdefghijklmnopqrstuvwxyz'; printf 'err-0123456789abcdefghijklmnopqrstuvwxyz' >&2"
    };
    let caps = OutputCaps::new(20, 20).with_total_bytes(20);
    let spec = direct_shell(script)
        .cwd(&env.allowed)
        .timeout(Duration::from_secs(10))
        .output_caps(caps);
    let result = runner
        .run_blocking(&spec, &RunOptions::new())
        .expect("run total cap");
    assert!(result.success());
    assert_eq!(result.stdout.text, format!("01234567{TRUNCATION_MARKER}"));
    assert!(result.stdout.truncated);
    assert_eq!(result.stdout.bytes_captured, 20);
    assert_eq!(result.stderr.text, "");
    assert_eq!(result.stderr.bytes_captured, 0);
    assert!(result.stderr.truncated);
    assert!(result.stderr.bytes_total >= 40);
    assert!(result.stdout.bytes_captured + result.stderr.bytes_captured <= 20);
}

#[test]
fn environment_is_explicit_isolated_and_free_of_host_secrets() {
    let env = TestEnv::new("env");
    let policy = env.policy();
    let runner = CommandRunner::with_direct_sandbox(policy.clone());
    let spec = if cfg!(windows) {
        // `set` prints the complete child environment as KEY=VALUE lines.
        CommandSpec::direct("cmd.exe", ["/C", "set"])
            .cwd(&env.allowed)
            .env("EXPLICIT_FLAG", "explicit-value")
            .timeout(Duration::from_secs(10))
    } else {
        CommandSpec::direct(
            "sh",
            [
                "-c",
                "printf 'HOME=%s\\nTMPDIR=%s\\nPATH=%s\\nDOTNET_ADD_GLOBAL_TOOLS_TO_PATH=%s\\nDOTNET_CLI_HOME=%s\\nGIT_CONFIG_NOSYSTEM=%s\\nGIT_CONFIG_GLOBAL=%s\\nEXPLICIT_FLAG=%s\\nATRIUM_SENTINEL=%s\\nDATABASE_URL=%s\\n' \"$HOME\" \"$TMPDIR\" \"$PATH\" \"$DOTNET_ADD_GLOBAL_TOOLS_TO_PATH\" \"$DOTNET_CLI_HOME\" \"$GIT_CONFIG_NOSYSTEM\" \"$GIT_CONFIG_GLOBAL\" \"$EXPLICIT_FLAG\" \"${ATRIUM_SENTINEL-unset}\" \"${DATABASE_URL-unset}\"",
            ],
        )
        .cwd(&env.allowed)
        .env("EXPLICIT_FLAG", "explicit-value")
        .timeout(Duration::from_secs(10))
    };
    let result = runner
        .run_blocking(&spec, &RunOptions::new())
        .expect("run env probe");
    assert!(result.success());

    if cfg!(windows) {
        let mut values = std::collections::BTreeMap::new();
        for line in result.stdout.text.lines() {
            if let Some((key, value)) = line.split_once('=')
                && !key.is_empty()
            {
                values.insert(key.to_owned(), value.to_owned());
            }
        }
        assert_eq!(
            values
                .get("DOTNET_ADD_GLOBAL_TOOLS_TO_PATH")
                .map(String::as_str),
            Some("false")
        );
        assert_eq!(
            values.get("GIT_CONFIG_NOSYSTEM").map(String::as_str),
            Some("1")
        );
        assert_eq!(
            values.get("EXPLICIT_FLAG").map(String::as_str),
            Some("explicit-value")
        );
        assert_eq!(
            values.get("PATH").map(String::as_str),
            Some(policy.environment_policy().path_value())
        );
        assert!(!values.keys().any(|key| key.starts_with("ATRIUM_")));
        assert!(!values.contains_key("DATABASE_URL"));
        let home = PathBuf::from(values.get("HOME").expect("HOME"));
        let tmp = PathBuf::from(values.get("TMPDIR").expect("TMPDIR"));
        let dotnet = PathBuf::from(values.get("DOTNET_CLI_HOME").expect("DOTNET_CLI_HOME"));
        assert!(home.starts_with(&env.run_root), "HOME={home:?}");
        assert!(tmp.starts_with(&env.run_root), "TMPDIR={tmp:?}");
        assert!(dotnet.starts_with(&env.run_root));
        assert_ne!(home, tmp);
    } else {
        let text = &result.stdout.text;
        assert!(text.contains("DOTNET_ADD_GLOBAL_TOOLS_TO_PATH=false\n"));
        assert!(text.contains("DOTNET_CLI_HOME="));
        assert!(text.contains("GIT_CONFIG_NOSYSTEM=1\n"));
        assert!(text.contains("GIT_CONFIG_GLOBAL=/dev/null\n"));
        assert!(text.contains("EXPLICIT_FLAG=explicit-value\n"));
        assert!(text.contains("ATRIUM_SENTINEL=unset\n"));
        assert!(text.contains("DATABASE_URL=unset\n"));
        let line_value = |prefix: &str| -> String {
            text.lines()
                .find_map(|line| line.strip_prefix(prefix))
                .unwrap_or_else(|| panic!("missing {prefix} in {text}"))
                .to_owned()
        };
        let home = PathBuf::from(line_value("HOME="));
        let tmp = PathBuf::from(line_value("TMPDIR="));
        let path = line_value("PATH=");
        let dotnet_home = PathBuf::from(line_value("DOTNET_CLI_HOME="));
        assert_eq!(path, policy.environment_policy().path_value());
        assert!(home.starts_with(&env.run_root), "HOME={home:?}");
        assert!(tmp.starts_with(&env.run_root), "TMPDIR={tmp:?}");
        assert!(dotnet_home.starts_with(&env.run_root));
        assert!(home.is_dir());
        assert!(tmp.is_dir());
        assert_ne!(home, tmp);
        if let Some(host_home) = std::env::var_os("HOME") {
            assert_ne!(PathBuf::from(host_home), home);
        }
    }
}

#[test]
fn env_policy_rejects_unsafe_additions_before_spawn() {
    let env = TestEnv::new("env-reject");
    let runner = env.runner();
    for (key, value) in [
        ("ATRIUM_SENTINEL", "value"),
        ("DATABASE_URL", "postgres://user:TEST_Pass@localhost/db"),
        ("OPENAI_API_KEY", "TEST_Key"),
        ("AWS_SECRET_ACCESS_KEY", "TEST_Aws"),
        ("PATH", "/tmp"),
        ("LD_PRELOAD", "bad.so"),
        ("GIT_CONFIG_NOSYSTEM", "0"),
    ] {
        let spec = direct_shell("echo nope")
            .cwd(&env.allowed)
            .env(key, value)
            .timeout(Duration::from_secs(5));
        let error = runner
            .run_blocking(&spec, &RunOptions::new())
            .expect_err("unsafe env must be rejected");
        assert!(
            matches!(error, ExecError::Environment(_)),
            "{key}: {error:?}"
        );
        assert!(error.is_infrastructure());
    }
    for key in [
        "ATRIUM_SENTINEL",
        "DATABASE_URL",
        "PATH",
        "GIT_CONFIG_NOSYSTEM",
    ] {
        let spec = direct_shell("echo nope")
            .cwd(&env.allowed)
            .secret_env(key, "TEST_Value")
            .timeout(Duration::from_secs(5));
        let error = runner
            .run_blocking(&spec, &RunOptions::new())
            .expect_err("platform secret channel key must be rejected");
        assert!(
            matches!(error, ExecError::Environment(_)),
            "{key}: {error:?}"
        );
    }
}

#[test]
fn secret_env_and_pattern_redaction_strip_captured_and_streamed_output() {
    let secret = "TEST_ProviderSecret_0123456789abcdefghij";
    let pattern_token = "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz";
    let env = TestEnv::new("secret");
    let chunks = Arc::new(Mutex::new(Vec::<StreamChunk>::new()));
    let chunks_clone = Arc::clone(&chunks);
    let callback = Arc::new(move |chunk: StreamChunk| {
        chunks_clone.lock().expect("lock chunks").push(chunk);
    });
    let script = if cfg!(windows) {
        format!("echo token=%RUNTIME_API_KEY% pattern={pattern_token}")
    } else {
        format!("printf 'token=%s pattern=%s\\n' \"$RUNTIME_API_KEY\" '{pattern_token}'")
    };
    let spec = direct_shell(&script)
        .cwd(&env.allowed)
        .secret_env("RUNTIME_API_KEY", secret)
        .output_caps(OutputCaps::per_stream(1024).with_stream_chunk_bytes(16))
        .timeout(Duration::from_secs(10));
    let result = env
        .runner()
        .run_blocking(&spec, &RunOptions::new().with_stream(callback))
        .expect("run secret probe");
    assert!(result.success());
    assert!(!result.stdout.text.contains(secret));
    assert!(!result.stdout.text.contains(pattern_token));
    assert!(result.stdout.text.contains("[REDACTED]"));
    let chunks = chunks.lock().expect("lock chunks");
    let streamed: String = chunks.iter().map(|chunk| chunk.text.as_str()).collect();
    assert!(!streamed.contains(secret));
    assert!(!streamed.contains(pattern_token));
    assert!(chunks.iter().all(|chunk| chunk.text.len() <= 16));
    assert!(chunks.iter().all(|chunk| !chunk.text.is_empty()));
}

#[test]
fn custom_redaction_hook_strips_application_sentinels() {
    struct SentinelHook;

    impl OutputRedactor for SentinelHook {
        fn redact(&self, text: &str) -> String {
            text.replace("CUSTOM_SENTINEL_123", "[CUSTOM_REDACTED]")
        }
    }

    let env = TestEnv::new("hook");
    let runner = env.runner().with_redactor(Arc::new(SentinelHook));
    let script = if cfg!(windows) {
        "echo value CUSTOM_SENTINEL_123 done"
    } else {
        "printf 'value CUSTOM_SENTINEL_123 done\\n'"
    };
    let spec = direct_shell(script)
        .cwd(&env.allowed)
        .timeout(Duration::from_secs(10));
    let result = runner
        .run_blocking(&spec, &RunOptions::new())
        .expect("run hook");
    assert!(result.success());
    assert!(!result.stdout.text.contains("CUSTOM_SENTINEL_123"));
    assert!(result.stdout.text.contains("[CUSTOM_REDACTED]"));
    assert!(result.stdout.text.contains("value"));
    assert!(result.stdout.text.contains("done"));
}

#[test]
fn pre_cancelled_token_does_not_spawn_or_create_side_effects() {
    let env = TestEnv::new("precancel");
    let token = CancelToken::new();
    token.cancel();
    let script = if cfg!(windows) {
        "echo x> cancelled-marker.txt"
    } else {
        "printf x > cancelled-marker.txt"
    };
    let marker = env.allowed.join("cancelled-marker.txt");
    let spec = direct_shell(script)
        .cwd(&env.allowed)
        .timeout(Duration::from_secs(5));
    let result = env
        .runner()
        .run_blocking(&spec, &RunOptions::new().with_cancel(token))
        .expect("pre-cancelled run");
    assert!(result.cancelled);
    assert!(!result.timed_out);
    assert!(!result.success());
    assert_eq!(result.exit.code, None);
    assert_eq!(result.exit.signal, None);
    assert_eq!(result.stdout.text, "");
    assert_eq!(result.stderr.text, "");
    assert!(!Path::new(&marker).exists(), "marker file must not exist");
}

struct RecordingSandbox {
    plans: Mutex<Vec<SandboxPlan>>,
    direct: DirectProcessSandbox,
}

impl RecordingSandbox {
    fn new() -> Self {
        Self {
            plans: Mutex::new(Vec::new()),
            direct: DirectProcessSandbox::new(),
        }
    }

    fn plans(&self) -> Vec<SandboxPlan> {
        self.plans.lock().expect("lock plans").clone()
    }
}

impl SandboxLauncher for RecordingSandbox {
    fn prepare(&self, plan: &SandboxPlan) -> Result<LaunchSpec, ExecError> {
        self.plans.lock().expect("lock plans").push(plan.clone());
        self.direct.prepare(plan)
    }

    fn capabilities(&self) -> SandboxCapabilityReport {
        self.direct.capabilities()
    }
}

#[test]
fn sandbox_plan_is_injected_and_secrets_are_not_forwarded_from_host() {
    let env = TestEnv::new("sandbox");
    let secret = "TEST_ProviderSecret_Plan_0123456789";
    let policy = env
        .policy_builder()
        .known_secret("TEST_KnownSecret_Value")
        .build()
        .expect("policy");
    let sandbox = Arc::new(RecordingSandbox::new());
    let runner = CommandRunner::new(policy.clone(), sandbox.clone());
    assert_eq!(
        runner.capabilities(),
        DirectProcessSandbox::new().capabilities()
    );
    assert!(!runner.capabilities().security_boundary);

    let script = if cfg!(windows) {
        "echo sandbox-ok"
    } else {
        "printf 'sandbox-ok\\n'"
    };
    let caps = OutputCaps::per_stream(2048).with_stream_chunk_bytes(128);
    let spec = direct_shell(script)
        .cwd(&env.allowed)
        .env("EXPLICIT_FLAG", "explicit-value")
        .secret_env("RUNTIME_API_KEY", secret)
        .timeout(Duration::from_secs(5))
        .output_caps(caps.clone());
    let result = runner
        .run_blocking(&spec, &RunOptions::new())
        .expect("run via recording sandbox");
    assert!(result.success());
    assert!(result.stdout.text.contains("sandbox-ok"));

    let plans = sandbox.plans();
    assert_eq!(plans.len(), 1);
    let plan = &plans[0];
    assert_eq!(plan.profile, SandboxProfile::Process);
    assert_eq!(PathBuf::from(&plan.cwd), env.allowed);
    assert_eq!(plan.timeout, Duration::from_secs(5));
    assert_eq!(plan.output_caps, caps);
    assert_eq!(plan.secret_env_keys, ["RUNTIME_API_KEY"]);
    assert_eq!(
        plan.env.get("EXPLICIT_FLAG").map(String::as_str),
        Some("explicit-value")
    );
    assert_eq!(
        plan.env.get("RUNTIME_API_KEY").map(String::as_str),
        Some(secret)
    );
    assert_eq!(
        plan.env.get("PATH").map(String::as_str),
        Some(policy.environment_policy().path_value())
    );
    assert!(!plan.env.keys().any(|key| key.starts_with("ATRIUM_")));
    assert!(!plan.env.contains_key("DATABASE_URL"));
    assert!(PathBuf::from(plan.env.get("HOME").expect("HOME")).starts_with(&env.run_root));
    assert_eq!(plan.process_group, cfg!(unix));

    let debug = format!("{plan:?}");
    assert!(!debug.contains(secret));
    assert!(!debug.contains("TEST_KnownSecret_Value"));
    assert!(!debug.contains("explicit-value"));
    assert!(debug.contains("RUNTIME_API_KEY"));

    // Future sandbox profile is rejected typed by the direct launcher; the plan still reaches
    // the injected launcher.
    let bubblewrap = direct_shell("echo nope")
        .cwd(&env.allowed)
        .sandbox_profile(SandboxProfile::Bubblewrap)
        .timeout(Duration::from_secs(5));
    let error = runner
        .run_blocking(&bubblewrap, &RunOptions::new())
        .expect_err("bubblewrap unsupported in P2");
    assert!(
        matches!(error, ExecError::UnsupportedSandbox(_)),
        "{error:?}"
    );
    assert!(error.is_infrastructure());
    let plans = sandbox.plans();
    assert_eq!(plans.len(), 2);
    assert_eq!(plans[1].profile, SandboxProfile::Bubblewrap);
}

#[test]
fn async_run_executes_and_reports_result() {
    let env = TestEnv::new("async");
    let runner = env.runner();
    let script = if cfg!(windows) {
        "echo async-ok"
    } else {
        "printf 'async-ok\\n'"
    };
    let spec = direct_shell(script)
        .cwd(&env.allowed)
        .timeout(Duration::from_secs(10));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let owned_runner = runner.clone();
    let owned_spec = spec.clone();
    let result = runtime
        .block_on(
            runtime.spawn(async move { owned_runner.run(&owned_spec, RunOptions::new()).await }),
        )
        .expect("join spawned async run")
        .expect("async run");
    assert!(result.success());
    assert!(result.stdout.text.contains("async-ok"));

    let token = CancelToken::new();
    token.cancel();
    let result = runtime
        .block_on(runner.run(&spec, RunOptions::new().with_cancel(token)))
        .expect("async pre-cancelled run");
    assert!(result.cancelled);
    assert!(!result.success());
}
