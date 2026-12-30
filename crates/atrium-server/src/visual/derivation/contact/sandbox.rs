//! A new PID namespace and parent-death chain per call. Only the two tools,
//! system libraries and three bounded streams are visible to the decoder.

use std::io::{ErrorKind, Read, Write};
use std::net::Shutdown;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn isolated(extra_mounts: &[&str]) -> Command {
    // bwrap forwards non-CLOEXEC descriptors. Close them in a single-threaded
    // launcher, never by racing with server threads enumerating their own FDs.
    // The launcher reads no media, does not fork, and execs with an empty env.
    let mut command = Command::new("/usr/bin/python3");
    command.env_clear().current_dir("/").args([
        "-ISB",
        "-c",
        "import os,sys\n\
         def fds(): return set(map(int,os.listdir('/proc/self/fd')))\n\
         os.closerange(3,max(fds())+1)\n\
         if fds() != {0,1,2,3}: sys.exit(1)\n\
         os.execve('/usr/bin/bwrap',sys.argv[1:],{})",
        "/usr/bin/bwrap",
    ]);
    command
        .args([
            "--unshare-all",
            "--unshare-user",
            "--disable-userns",
            "--die-with-parent",
            "--new-session",
            "--cap-drop",
            "ALL",
            "--ro-bind",
            "/usr/lib",
            "/usr/lib",
            "--ro-bind-try",
            "/usr/lib64",
            "/usr/lib64",
            "--symlink",
            "usr/lib",
            "/lib",
            "--symlink",
            "usr/lib64",
            "/lib64",
            "--ro-bind",
            "/usr/bin/ffmpeg",
            "/ffmpeg",
            "--ro-bind",
            "/usr/bin/prlimit",
            "/prlimit",
        ])
        .args(extra_mounts)
        .args(["--remount-ro", "/", "--chdir", "/"]);
    command
}

struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        // bwrap --die-with-parent tears down the namespace init and its
        // descendants even on early return (timeout, overflow, I/O failure).
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn channel(direction: Shutdown) -> Option<(UnixStream, Stdio)> {
    let (parent, child) = UnixStream::pair().ok()?;
    parent.set_nonblocking(true).ok()?;
    parent.shutdown(direction).ok()?;
    Some((parent, Stdio::from(OwnedFd::from(child))))
}

#[derive(PartialEq, Eq)]
enum ReadState {
    Eof,
    Pending,
    Progress,
}

fn drain(stream: &mut UnixStream, output: &mut Vec<u8>, limit: usize) -> Option<ReadState> {
    let mut buf = [0; 16384];
    match stream.read(&mut buf) {
        Ok(0) => Some(ReadState::Eof),
        Ok(n) if n + output.len() <= limit => {
            output.extend_from_slice(&buf[..n]);
            Some(ReadState::Progress)
        }
        Err(e) if e.kind() == ErrorKind::WouldBlock => Some(ReadState::Pending),
        _ => None,
    }
}

fn exchange(
    command: &mut Command,
    mut input: &[u8],
    limit: usize,
    timeout: Duration,
) -> Option<(Vec<u8>, Vec<u8>)> {
    let start = Instant::now();
    let (mut send, stdin) = channel(Shutdown::Read)?;
    let (mut rgb, stdout) = channel(Shutdown::Write)?;
    let (mut pts, stderr) = channel(Shutdown::Write)?;
    let mut guard = Guard(
        command
            .stdin(stdin)
            .stdout(stdout)
            .stderr(stderr)
            .spawn()
            .ok()?,
    );
    // Command retains the child endpoints after spawn; release them for EOF.
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut pixels = Vec::with_capacity(limit);
    let mut times = Vec::new();
    let mut closed = false;
    while start.elapsed() < timeout {
        let mut progress = false;
        if !input.is_empty() {
            match send.write(input) {
                Ok(0) => return None,
                Ok(n) => {
                    input = &input[n..];
                    progress = true;
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                Err(_) => return None,
            }
        }
        if input.is_empty() && !closed {
            send.shutdown(Shutdown::Write).ok()?;
            closed = true;
        }
        let a = drain(&mut rgb, &mut pixels, limit)?;
        let b = drain(&mut pts, &mut times, 32768)?;
        if a == ReadState::Eof
            && b == ReadState::Eof
            && let Some(status) = guard.0.try_wait().ok()?
        {
            #[cfg(test)]
            eprintln!(
                "isolated process: {status}; sent all={closed}; RGB bytes={}/{}; metadata bytes={}",
                pixels.len(),
                limit,
                times.len()
            );
            return (closed && status.success()).then_some((pixels, times));
        }
        if !progress && a != ReadState::Progress && b != ReadState::Progress {
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    #[cfg(test)]
    eprintln!("isolated process exceeded {timeout:?}");
    None
}

fn limited(extra_mounts: &[&str]) -> Command {
    let mut command = isolated(extra_mounts);
    // FFmpeg still creates pipeline threads with a single codec thread.
    // Bound their default stacks and glibc's arena reservations inside the
    // existing 512 MiB address space, independent of the launching service.
    command.args([
        "--setenv",
        "MALLOC_ARENA_MAX",
        "1",
        "--",
        "/prlimit",
        "--as=536870912",
        "--stack=8388608",
        "--cpu=3",
        "--core=0",
        "--nofile=32",
        "--fsize=0",
        "--",
    ]);
    command
}

fn decoder() -> Command {
    let mut command = limited(&[]);
    command.arg("/ffmpeg");
    command
}

pub(super) fn run(
    bytes: &[u8],
    filter: &str,
    limit: usize,
    timeout: Duration,
) -> Option<(Vec<u8>, Vec<u8>)> {
    let mut command = decoder();
    command.args([
        "-nostdin",
        "-loglevel",
        "quiet",
        "-xerror",
        "-cpucount",
        "1",
        "-filter_threads",
        "1",
        "-threads",
        "1",
        "-max_pixels",
        "2073600",
        "-protocol_whitelist",
        "pipe",
        "-format_whitelist",
        "matroska,webm",
        "-codec_whitelist",
        "vp8",
        "-f",
        "matroska",
        "-noautorotate",
        "-copyts",
        "-i",
        "pipe:0",
        "-map",
        "0:v:0",
        "-an",
        "-sn",
        "-dn",
        "-vf",
        filter,
        "-frames:v",
        "301",
        "-fps_mode",
        "passthrough",
        "-threads",
        "1",
        "-f",
        "rawvideo",
        "pipe:1",
    ]);
    exchange(&mut command, bytes, limit, timeout)
}

#[test]
#[ignore = "requires Linux user namespaces and bubblewrap"]
fn real_webm_contact_sandbox() {
    use std::process::Stdio;

    // Surface dynamic loader and resource-limit errors separately from
    // decoding. Only this fixed version probe inherits the test's stderr.
    let version = decoder()
        .arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status()
        .unwrap();
    assert!(version.success(), "isolated FFmpeg startup: {version}");

    // This trusted probe replaces FFmpeg inside the same namespace setup.
    let probe = limited(&["--ro-bind", "/usr/bin/python3", "/usr/bin/python3"]);
    let status = Command::new("/usr/bin/python3")
        .env_clear()
        .current_dir("/")
        .args(["-ISB", "-c",
            "import os,sys\nos.dup2(0,77)\nos.execv(sys.argv[1],sys.argv[1:])"])
        .arg(probe.get_program())
        .args(probe.get_args())
        .args([
            "/usr/bin/python3", "-IS", "-c",
            "import os,resource,socket\n\
             assert not any(os.path.exists(p) for p in ['/proc','/home','/work','/etc','/dev','/run','/tmp'])\n\
             assert resource.getrlimit(resource.RLIMIT_AS) == (536870912,)*2\n\
             assert resource.getrlimit(resource.RLIMIT_STACK) == (8388608,)*2\n\
             assert os.environ.pop('MALLOC_ARENA_MAX',None) == '1'\n\
             assert not os.environ.keys() - {'PWD','LC_CTYPE'}\n\
             assert os.statvfs('/').f_flag & os.ST_RDONLY\n\
             assert all(name == 'lo' for _,name in socket.if_nameindex())\n\
             for fd in range(3,256):\n    try: os.fstat(fd)\n    except OSError: continue\n    raise AssertionError(fd)",
        ])
        .stdin(Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
    let mut command = isolated(&["--ro-bind", "/usr/bin/sleep", "/sleep"]);
    command.args(["--", "/sleep", "20"]);
    let start = Instant::now();
    assert!(exchange(&mut command, &[], 0, Duration::from_millis(150)).is_none());
    assert!((Duration::from_millis(150)..Duration::from_secs(2)).contains(&start.elapsed()));

    // Both the probe and its fork keep stdout open. EOF after dropping the guard
    // proves that killing the monitor also tears down the descendant processes.
    let (mut reader, writer) = UnixStream::pair().unwrap();
    reader
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let child = isolated(&["--ro-bind", "/usr/bin/python3", "/usr/bin/python3"])
        .args([
            "--",
            "/usr/bin/python3",
            "-IS",
            "-c",
            "import os,time\nos.fork()\nos.write(1,b'x')\ntime.sleep(20)",
        ])
        .stdout(Stdio::from(OwnedFd::from(writer)))
        .spawn()
        .unwrap();
    let guard = Guard(child);
    reader.read_exact(&mut [0; 2]).unwrap();
    drop(guard);
    assert_eq!(reader.read(&mut [0]).unwrap(), 0);
}
