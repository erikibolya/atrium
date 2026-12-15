//! P2-04 Unix/Linux process-group containment tests (Linux CI authoritative).
#![cfg(unix)]

use std::fs;
use std::future::Future;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::task::{Context, Waker};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use atrium_worker::exec::{
    CancelToken, CommandRunner, CommandSpec, ExecPolicy, ExecPolicyBuilder, OutputCaps, RunOptions,
    StreamChunk,
};

static NEXT_TEST_ID: AtomicU64 = AtomicU64::new(0);

struct TestEnv {
    root: PathBuf,
    allowed: PathBuf,
    run_root: PathBuf,
}

impl TestEnv {
    fn new(label: &str) -> Self {
        let id = NEXT_TEST_ID.fetch_add(1, Ordering::SeqCst);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let root = std::env::temp_dir().join(format!(
            "atrium-p2-04-unix-{label}-{}-{id}-{nanos}",
            std::process::id()
        ));
        let allowed = root.join("allowed");
        let run_root = allowed.join("run");
        fs::create_dir_all(&run_root).expect("create test dirs");
        let root = fs::canonicalize(&root).expect("canonical root");
        let allowed = fs::canonicalize(&allowed).expect("canonical allowed");
        let run_root = fs::canonicalize(&run_root).expect("canonical run root");
        Self {
            root,
            allowed,
            run_root,
        }
    }

    fn policy_builder(&self) -> ExecPolicyBuilder {
        let tool_dir = if PathBuf::from("/bin").is_dir() {
            PathBuf::from("/bin")
        } else {
            PathBuf::from("/usr/bin")
        };
        ExecPolicy::builder()
            .allowed_root(&self.allowed)
            .run_root(&self.run_root)
            .path_dir(tool_dir)
    }

    fn runner(&self) -> CommandRunner {
        CommandRunner::with_direct_sandbox(self.policy_builder().build().expect("policy"))
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn shell(script: &str) -> CommandSpec {
    CommandSpec::direct("sh", ["-c", script])
}

fn parse_grandchild_pid(stdout: &str) -> u32 {
    stdout
        .lines()
        .find_map(|line| line.strip_prefix("GRANDCHILD="))
        .and_then(|value| value.trim().parse::<u32>().ok())
        .unwrap_or_else(|| panic!("missing GRANDCHILD pid in stdout: {stdout:?}"))
}

#[cfg(target_os = "linux")]
fn process_is_alive(pid: u32) -> bool {
    let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) else {
        return false;
    };
    let Some((_, rest)) = stat.rsplit_once(')') else {
        return false;
    };
    let state = rest.trim_start().chars().next();
    !matches!(state, Some('Z' | 'X' | 'x'))
}

#[cfg(not(target_os = "linux"))]
fn process_is_alive(pid: u32) -> bool {
    std::process::Command::new("/bin/sh")
        .args(["-c", &format!("kill -0 {pid} 2>/dev/null")])
        .status()
        .is_ok_and(|status| status.success())
}

fn assert_process_gone(pid: u32) {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if !process_is_alive(pid) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "process {pid} is still alive after runner returned"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn exit_codes_and_terminating_signals_are_reported() {
    let env = TestEnv::new("signals");
    let runner = env.runner();
    let ok = shell("printf ok")
        .cwd(&env.allowed)
        .timeout(Duration::from_secs(5));
    let result = runner
        .run_blocking(&ok, &RunOptions::new())
        .expect("run ok");
    assert!(result.success());
    assert_eq!(result.exit.code, Some(0));
    assert_eq!(result.exit.signal, None);

    let signaled = shell("kill -TERM $$")
        .cwd(&env.allowed)
        .timeout(Duration::from_secs(5));
    let result = runner
        .run_blocking(&signaled, &RunOptions::new())
        .expect("run signaled");
    assert!(!result.success());
    assert_eq!(result.exit.code, None);
    assert_eq!(result.exit.signal, Some(15));
    assert!(!result.timed_out);
    assert!(!result.cancelled);
}

#[test]
fn timeout_sends_term_then_kills_whole_group_after_grace() {
    let env = TestEnv::new("timeout");
    let runner = CommandRunner::with_direct_sandbox(
        env.policy_builder()
            .termination_grace(Duration::from_millis(120))
            .build()
            .expect("policy"),
    );
    let spec = shell("trap '' TERM; sleep 30 & echo \"GRANDCHILD=$!\"; wait")
        .cwd(&env.allowed)
        .timeout(Duration::from_millis(350));
    let result = runner
        .run_blocking(&spec, &RunOptions::new())
        .expect("run timeout");
    assert!(result.timed_out);
    assert!(!result.cancelled);
    assert!(!result.success());
    assert!(
        result.duration >= Duration::from_millis(250),
        "duration {:?}",
        result.duration
    );
    assert!(
        result.duration < Duration::from_secs(5),
        "timeout took too long: {:?}",
        result.duration
    );
    let pid = parse_grandchild_pid(&result.stdout.text);
    assert_process_gone(pid);
}

#[test]
fn normal_exit_cleans_up_background_grandchild_in_process_group() {
    let env = TestEnv::new("orphan");
    let runner = env.runner();
    let spec = shell("sleep 30 & echo \"GRANDCHILD=$!\"; exit 0")
        .cwd(&env.allowed)
        .timeout(Duration::from_secs(5));
    let result = runner
        .run_blocking(&spec, &RunOptions::new())
        .expect("run background");
    assert!(result.success());
    assert_eq!(result.exit.code, Some(0));
    let pid = parse_grandchild_pid(&result.stdout.text);
    assert_process_gone(pid);
}

#[test]
fn cancellation_from_stream_callback_kills_group_and_returns_cancelled() {
    let env = TestEnv::new("cancel");
    let runner = CommandRunner::with_direct_sandbox(
        env.policy_builder()
            .termination_grace(Duration::from_millis(120))
            .build()
            .expect("policy"),
    );
    let token = CancelToken::new();
    let chunks = Arc::new(Mutex::new(Vec::<StreamChunk>::new()));
    let chunks_clone = Arc::clone(&chunks);
    let token_clone = token.clone();
    let callback = Arc::new(move |chunk: StreamChunk| {
        let should_cancel = chunk.text.contains("GRANDCHILD=");
        chunks_clone.lock().expect("lock chunks").push(chunk);
        if should_cancel {
            token_clone.cancel();
        }
    });
    let script = "sleep 30 & echo \"GRANDCHILD=$!\"; i=0; while [ $i -lt 300 ]; do echo \"padding-line-$i-abcdefghijklmnopqrstuvwxyz\"; i=$((i+1)); done; wait";
    let spec = shell(script)
        .cwd(&env.allowed)
        .output_caps(OutputCaps::per_stream(65536).with_stream_chunk_bytes(32))
        .timeout(Duration::from_secs(10));
    let result = runner
        .run_blocking(
            &spec,
            &RunOptions::new()
                .with_cancel(token.clone())
                .with_stream(callback),
        )
        .expect("run cancel");
    assert!(result.cancelled);
    assert!(!result.timed_out);
    assert!(!result.success());
    assert!(result.duration < Duration::from_secs(5));
    assert!(token.is_cancelled());
    let pid = parse_grandchild_pid(&result.stdout.text);
    assert_process_gone(pid);
    let chunks = chunks.lock().expect("lock chunks");
    assert!(
        chunks
            .iter()
            .any(|chunk| chunk.text.contains("GRANDCHILD="))
    );
    assert!(chunks.iter().all(|chunk| chunk.text.len() <= 32));
    assert!(chunks.iter().all(|chunk| !chunk.text.is_empty()));
}

#[test]
fn graceful_term_handler_can_exit_before_kill_grace() {
    let env = TestEnv::new("graceful");
    let runner = CommandRunner::with_direct_sandbox(
        env.policy_builder()
            .termination_grace(Duration::from_secs(2))
            .build()
            .expect("policy"),
    );
    let spec = shell(
        "trap 'printf graceful > marker.txt; exit 0' TERM; printf 'ready\\n'; sleep 30; printf unreachable",
    )
    .cwd(&env.allowed)
    .timeout(Duration::from_millis(700));
    let result = runner
        .run_blocking(&spec, &RunOptions::new())
        .expect("run graceful timeout");
    assert!(result.timed_out);
    assert!(!result.cancelled);
    assert!(!result.success());
    let marker = env.allowed.join("marker.txt");
    let contents = fs::read_to_string(&marker).expect("TERM handler wrote marker");
    assert_eq!(contents, "graceful");
    assert!(
        result.duration < Duration::from_secs(3),
        "graceful handler should exit before SIGKILL grace: {:?}",
        result.duration
    );
}

#[test]
fn concurrent_commands_have_isolated_process_groups() {
    let env = TestEnv::new("concurrent");
    let policy = env
        .policy_builder()
        .termination_grace(Duration::from_millis(100))
        .build()
        .expect("policy");
    let runner = CommandRunner::with_direct_sandbox(policy);
    let slow_runner = runner.clone();
    let slow_cwd = env.allowed.clone();
    let slow = std::thread::spawn(move || {
        let spec = shell("sleep 30 & wait")
            .cwd(&slow_cwd)
            .timeout(Duration::from_millis(150));
        slow_runner
            .run_blocking(&spec, &RunOptions::new())
            .expect("slow command")
    });
    let fast_cwd = env.allowed.clone();
    let fast = std::thread::spawn(move || {
        let spec = shell("sleep 1; printf B-done")
            .cwd(&fast_cwd)
            .timeout(Duration::from_secs(5));
        runner
            .run_blocking(&spec, &RunOptions::new())
            .expect("fast command")
    });
    let slow_result = slow.join().expect("slow thread");
    let fast_result = fast.join().expect("fast thread");
    assert!(slow_result.timed_out);
    assert!(!slow_result.success());
    assert!(fast_result.success(), "fast result: {fast_result:?}");
    assert_eq!(fast_result.stdout.text, "B-done");
}

#[test]
fn child_writes_stay_under_run_root_and_host_home_is_untouched() {
    let env = TestEnv::new("home-writes");
    let runner = env.runner();
    let spec = shell(
        "printf child-home > \"$HOME/child.txt\"; printf child-tmp > \"$TMPDIR/tmp.txt\"; printf '%s|%s|%s' \"$HOME\" \"$TMPDIR\" \"${ATRIUM_SENTINEL-unset}\"",
    )
    .cwd(&env.allowed)
    .timeout(Duration::from_secs(10));
    let result = runner
        .run_blocking(&spec, &RunOptions::new())
        .expect("run home writes");
    assert!(result.success());
    let parts: Vec<&str> = result.stdout.text.split('|').collect();
    assert_eq!(parts.len(), 3, "stdout={:?}", result.stdout.text);
    let home = PathBuf::from(parts[0]);
    let tmp = PathBuf::from(parts[1]);
    assert!(home.starts_with(&env.run_root));
    assert!(tmp.starts_with(&env.run_root));
    assert_eq!(parts[2], "unset");
    assert_eq!(
        fs::read_to_string(home.join("child.txt")).expect("child home file"),
        "child-home"
    );
    assert_eq!(
        fs::read_to_string(tmp.join("tmp.txt")).expect("child tmp file"),
        "child-tmp"
    );
    if let Some(host_home) = std::env::var_os("HOME") {
        let host_home = PathBuf::from(host_home);
        assert_ne!(host_home, home);
        assert!(!host_home.join("child.txt").exists());
    }
}

#[test]
fn non_utf8_output_is_decoded_lossily_without_panicking() {
    let env = TestEnv::new("nonutf8");
    let runner = env.runner();
    let spec = shell("printf 'ok \\377\\376 end'")
        .cwd(&env.allowed)
        .timeout(Duration::from_secs(5));
    let result = runner
        .run_blocking(&spec, &RunOptions::new())
        .expect("run non-utf8");
    assert!(result.success());
    assert!(result.stdout.text.starts_with("ok "));
    assert!(result.stdout.text.contains('\u{FFFD}'));
    assert!(result.stdout.text.ends_with(" end"));
    assert_eq!(result.stdout.bytes_total, 9);
    assert_eq!(result.stdout.bytes_captured, result.stdout.text.len());
}

#[test]
fn long_output_streaming_is_bounded_and_redacted() {
    let env = TestEnv::new("stream");
    let runner = env.runner();
    let secret = "TEST_StreamingRuntimeSecret_0123456789";
    let pattern = "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz";
    let chunks = Arc::new(Mutex::new(Vec::<StreamChunk>::new()));
    let chunks_clone = Arc::clone(&chunks);
    let callback = Arc::new(move |chunk: StreamChunk| {
        chunks_clone.lock().expect("lock chunks").push(chunk);
    });
    let script = format!(
        "i=0; while [ $i -lt 120 ]; do printf 'line-%03d token=%s pattern=%s tail-padding-abcdefghijklmnopqrstuvwxyz\\n' \"$i\" \"$RUNTIME_API_KEY\" '{pattern}'; i=$((i+1)); done"
    );
    let cap = 1024usize;
    let spec = shell(&script)
        .cwd(&env.allowed)
        .secret_env("RUNTIME_API_KEY", secret)
        .output_caps(OutputCaps::per_stream(cap).with_stream_chunk_bytes(17))
        .timeout(Duration::from_secs(10));
    let result = runner
        .run_blocking(&spec, &RunOptions::new().with_stream(callback))
        .expect("run streaming");
    assert!(result.success());
    assert!(result.stdout.truncated);
    assert!(result.stdout.bytes_captured <= cap);
    assert_eq!(result.stdout.bytes_captured, result.stdout.text.len());
    assert!(result.stdout.bytes_total > cap as u64);
    assert!(!result.stdout.text.contains(secret));
    assert!(!result.stdout.text.contains(pattern));
    let chunks = chunks.lock().expect("lock chunks");
    assert!(!chunks.is_empty());
    assert!(chunks.iter().all(|chunk| chunk.text.len() <= 17));
    assert!(chunks.iter().all(|chunk| !chunk.text.is_empty()));
    let streamed: String = chunks.iter().map(|chunk| chunk.text.as_str()).collect();
    assert!(!streamed.contains(secret));
    assert!(!streamed.contains(pattern));
    let streamed_bytes: usize = chunks.iter().map(|chunk| chunk.text.len()).sum();
    assert!(streamed_bytes <= cap);
}

#[test]
fn async_future_drop_cancels_and_reaps_running_process_group() {
    let env = TestEnv::new("async-drop");
    let runner = CommandRunner::with_direct_sandbox(
        env.policy_builder()
            .termination_grace(Duration::from_millis(120))
            .build()
            .expect("policy"),
    );
    let (sender, receiver) = mpsc::channel::<StreamChunk>();
    let callback = Arc::new(move |chunk: StreamChunk| {
        let _ = sender.send(chunk);
    });
    let spec = shell("sleep 30 & echo \"GRANDCHILD=$!\"; printf 'ready\\n'; wait")
        .cwd(&env.allowed)
        .timeout(Duration::from_secs(30));
    let options = RunOptions::new().with_stream(callback);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let mut future = Box::pin(async move { runner.run(&spec, options).await });
    let pid = {
        let _guard = runtime.enter();
        let mut context = Context::from_waker(Waker::noop());
        assert!(future.as_mut().poll(&mut context).is_pending());
        let first = receiver
            .recv_timeout(Duration::from_secs(5))
            .expect("receive first streamed line");
        assert!(first.text.contains("GRANDCHILD="), "chunk: {first:?}");
        parse_grandchild_pid(&first.text)
    };
    drop(future);
    assert_process_gone(pid);
    drop(runtime);
}

#[test]
fn process_specs_with_future_sandbox_profile_and_cwd_validation_do_not_spawn() {
    let env = TestEnv::new("no-spawn");
    let runner = env.runner();
    let marker = env.allowed.join("should-not-exist.txt");
    let spec = shell("printf x > should-not-exist.txt")
        .cwd(env.allowed.join(".."))
        .timeout(Duration::from_secs(5));
    assert!(runner.run_blocking(&spec, &RunOptions::new()).is_err());
    assert!(!marker.exists());
}
