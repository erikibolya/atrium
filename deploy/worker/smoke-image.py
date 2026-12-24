"""Verify the shipped static renderer in a disposable, offline worker container."""

import json
import subprocess
import sys


def main(image: str) -> None:
    request = {
        "protocol_version": 1,
        "request_id": "018fd419-748a-7aa4-b9ff-a8c7c865f047",
        "action": "render",
        "adapter": "static-html",
        "adapter_config": {"entry": "index.html", "styles": "built"},
        "project": {
            "project_id": "018fd419-748a-7aa4-b9ff-a8c7c865f048",
            "source_dir": ".",
            "source_commit": "b" * 40,
        },
        "output_dir": "output",
        "variants": [{
            "id": "desktop",
            "name": "Desktop",
            "viewport": {"width": 1280, "height": 720, "device_scale_factor": 1.0},
        }],
        "limits": {
            "wall_timeout_ms": 180000, "cpu_seconds": 120,
            "memory_bytes": 2147483648, "address_space_bytes": 6442450944,
            "max_artifacts": 200, "max_artifact_bytes": 26214400,
            "max_total_artifact_bytes": 134217728, "max_output_bytes": 1048576,
        },
    }
    script = """
        test "$(id -u)" = 10001
        cd /tmp
        mkdir source output
        echo '<!doctype html><html><head><link rel="stylesheet" href="style.css"></head><body><h1>Preview</h1><script>window.untrusted()</script></body></html>' > source/index.html
        echo 'h1 { font-size: 32px }' > source/style.css
        /opt/atrium/bin/atrium-renderer-static-html
        grep -q '^<html' output/variants/desktop/index.html
        grep -q Preview output/variants/desktop/index.html
        grep -q '32px' output/variants/desktop/style.css
        if grep -q 'untrusted' output/variants/desktop/index.html; then exit 2; fi
    """
    result = subprocess.run(
        ["docker", "run", "--pull=never", "--rm", "-i", "--network=none", "--read-only",
         "--tmpfs", "/tmp:rw,noexec,nosuid,nodev,size=16m,mode=1777", "--cap-drop=ALL",
         "--pids-limit=32", "--memory=128m", "--entrypoint", "/bin/sh", image, "-eu", "-c", script],
        input=json.dumps(request) + "\n", text=True, stdout=subprocess.PIPE,
        timeout=30, check=False,
    )
    messages = [json.loads(line) for line in result.stdout.splitlines() if line.strip()]
    terminal = [m for m in messages if m["type"] in ("result", "error")]
    if result.returncode or len(terminal) != 1 or terminal[0]["type"] != "result":
        raise SystemExit(f"Static preview failed, exit={result.returncode}: {terminal}")
    variant = terminal[0]["manifest"]["variants"][0]
    if variant["preview_path"] != "variants/desktop/index.html":
        raise SystemExit("Unexpected preview path")
    print("static-html: non-root offline render, CSS, sanitization and manifest passed")


if __name__ == "__main__":
    if len(sys.argv) != 2 or sys.argv[1].startswith("-"):
        raise SystemExit("usage: python3 deploy/worker/smoke-image.py LOCAL_IMAGE")
    main(sys.argv[1])
