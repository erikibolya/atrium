"""Check worker Docker arguments in isolation without access to a Docker socket."""

import os
from pathlib import Path
import subprocess
import tempfile
import unittest


class LocalDeploy(unittest.TestCase):
    def test_host_volume_is_read_only_and_cleanup_stays_local(self):
        script = Path(__file__).with_name("deploy-local.sh").resolve()
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            samples = root / "host drive"
            samples.mkdir()
            log = root / "calls"
            client = root / "docker"
            client.write_text(
                '#!/bin/sh\nprintf "%s\\n" "$@" >> "$LOG"\n'
                'case "$1" in inspect) echo true ;; image) echo same ;; esac\n'
            )
            client.chmod(0o700)
            (root / "fstrim").symlink_to(client)
            env = {
                "PATH": f"{root}:/usr/bin:/bin",
                "LOG": str(log),
                "ATRIUM_WORKER_HOST_SPACE_DIR": str(samples),
                "ATRIUM_WORKER_OPENCODE_BIN": str(client),
                "ATRIUM_WORKER_ENV_FILE": str(client),
                "ATRIUM_WORKER_TOKEN_FILE": str(client),
                "ATRIUM_WORKER_START_GRACE_SECONDS": "0",
                "ATRIUM_BUILD_COMMIT": "test",
            }
            # Do not invoke the deploy script unless the real CLI is shadowed.
            self.assertTrue(os.access(client, os.X_OK))
            subprocess.run(["bash", script], env=env, check=True, capture_output=True)
            args = log.read_text().splitlines()
            self.assertIn(f"type=bind,src={samples},dst=/run/atrium-disk,readonly", args)
            self.assertIn("ATRIUM_WORKER_HOST_SPACE_FILE=/run/atrium-disk/host-space.json", args)
            self.assertNotIn("prune", args)
            self.assertNotIn("-av", args)
            for bad in ["missing", "bad,path", "link"]:
                log.write_text("")
                if bad == "link":
                    (root / bad).symlink_to(samples, target_is_directory=True)
                env["ATRIUM_WORKER_HOST_SPACE_DIR"] = str(root / bad)
                run = subprocess.run(["bash", script], env=env, capture_output=True)
                self.assertNotEqual(run.returncode, 0)
                self.assertNotIn("rm", log.read_text().splitlines())


if __name__ == "__main__":
    unittest.main()
