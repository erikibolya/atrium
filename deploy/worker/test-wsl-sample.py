"""Exercise the fixed WSL receiver as an ordinary Linux user in a temporary home."""

import json
import os
from pathlib import Path
import subprocess
import tempfile
import time
import unittest


class WslSample(unittest.TestCase):
    def test_wsl_mirror_requires_a_private_directory_and_preserves_unrelated_files(self):
        source = Path(__file__).resolve().parents[2] / "crates/atrium-worker/src/disk/publish_wsl.py"
        with tempfile.TemporaryDirectory() as home:
            now = int(time.time())
            directory = Path(home) / ".atrium-disk"
            sample = directory / "host-space.json"

            def send(free):
                return subprocess.run(
                    ["/usr/bin/python3", "-I", "-S", "-", str(now), str(free)],
                    env={"HOME": home}, input=source.read_bytes(), capture_output=True,
                )

            self.assertNotEqual(send(10).returncode, 0)
            directory.mkdir(mode=0o700)
            for free in (100 << 30, 0):
                result = send(free)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(json.loads(sample.read_text()), {"sampled_at": now, "free_bytes": free})
                self.assertEqual(sample.stat().st_mode & 0o777, 0o600)
            keep = Path(home) / "keep"
            for value in (-1, 2**64):
                self.assertNotEqual(send(value).returncode, 0)
            sample.chmod(0o644)
            self.assertNotEqual(send(20).returncode, 0)
            sample.chmod(0o600)
            os.link(sample, keep)
            self.assertNotEqual(send(20).returncode, 0)
            sample.unlink()
            sample.symlink_to(keep)
            self.assertNotEqual(send(20).returncode, 0)
            self.assertTrue(sample.is_symlink())
            sample.unlink()
            sample.write_text("unrelated")
            self.assertNotEqual(send(20).returncode, 0)
            self.assertEqual(sample.read_text(), "unrelated")
            self.assertEqual(json.loads(keep.read_text())["free_bytes"], 0)
            sample.unlink()
            directory.chmod(0o777)
            self.assertNotEqual(send(10).returncode, 0)
            self.assertFalse(sample.exists())
            directory.chmod(0o700)
            other = Path(home) / "elsewhere"
            directory.rename(other)
            directory.symlink_to(other)
            self.assertNotEqual(send(10).returncode, 0)
            self.assertFalse(sample.exists())


if __name__ == "__main__":
    unittest.main()
