"""Embedded receiver for the two numeric host readings. Run as the WSL user."""
import fcntl
import json
import os
import stat
import sys
import time


def require(ok):
    if not ok:
        raise SystemExit("Unsafe host sample or directory")


def valid(value):
    return (isinstance(value, dict) and value.keys() == {"sampled_at", "free_bytes"}
            and all(type(n) is int and 0 <= n < 2**64 for n in value.values()))


def existing(directory, name):
    try:
        meta = os.stat(name, dir_fd=directory, follow_symlinks=False)
    except FileNotFoundError:
        return None
    require(stat.S_ISREG(meta.st_mode) and meta.st_uid == os.geteuid()
            and stat.S_IMODE(meta.st_mode) == 0o600 and meta.st_nlink == 1
            and meta.st_size <= 512)
    fd = os.open(name, os.O_RDONLY | os.O_NONBLOCK | os.O_NOFOLLOW, dir_fd=directory)
    with os.fdopen(fd, "rb") as stream:
        require(os.path.samestat(meta, os.fstat(fd)))
        raw = stream.read(513)
        old = json.loads(raw)
        require(valid(old) and json.dumps(old, separators=(",", ":")).encode() == raw)
        return meta.st_ino, meta.st_ctime_ns


def main():
    sample = {"sampled_at": int(sys.argv[1]), "free_bytes": int(sys.argv[2])}
    require(valid(sample) and -5 <= int(time.time()) - sample["sampled_at"] <= 120)
    home = os.environ["HOME"]
    require(os.path.isabs(home) and os.path.realpath(home) == home and os.geteuid() != 0)
    directory = os.open(os.path.join(home, ".atrium-disk"),
                        os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    meta = os.fstat(directory)
    require(meta.st_uid == os.geteuid() and stat.S_IMODE(meta.st_mode) == 0o700)
    fcntl.flock(directory, fcntl.LOCK_EX | fcntl.LOCK_NB)
    name = "host-space.json"
    original = existing(directory, name)
    tmp = ".sample-" + os.urandom(16).hex()
    fd = os.open(tmp, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600,
                 dir_fd=directory)
    try:
        with os.fdopen(fd, "w", encoding="ascii") as output:
            json.dump(sample, output, separators=(",", ":"))
            output.flush()
            os.fsync(fd)
        require(existing(directory, name) == original)
        os.replace(tmp, name, src_dir_fd=directory, dst_dir_fd=directory)
    except BaseException:
        os.unlink(tmp, dir_fd=directory)
        raise


if __name__ == "__main__":
    main()
