# Atrium worker container notes

`Dockerfile` builds the Rust `atrium-worker` binary into a small Debian image with
`ca-certificates`, `git` and `bubblewrap`. The worker still spawns the owner-provided OpenCode
binary per run; OpenCode and provider credentials are never baked into the image.

## Mounts and configuration

- `/etc/atrium-worker/worker.env` (`--env-file` or bind mount): non-secret settings from
  `deploy/wsl/worker.env.example`. Set `ATRIUM_SERVER_URL=https://...` for Holly; TLS verifies
  public roots with the compiled-in Mozilla CA store (custom private CAs are not supported yet).
  Worker capacity is derived from visible cores/RAM (`ATRIUM_WORKER_CAPACITY` may only lower the
  `1..=12` recommendation; server-side Ops capacity/build-capacity overrides apply on the next
  heartbeat without restart); `ATRIUM_WORKER_BUILD_CLEANUP` (default enabled) bounds startup/idle
  cleanup of stale run `target/` and `tmp/executor/*` dirs; `ATRIUM_WORKER_BUILD_CAPACITY` (default 2, `1..=12`) independently
  caps concurrent heavy verify/build and design.render stages.
- `/etc/atrium-worker/worker.token`: mode `0600` agent token file (`atr_agt_...`).
- `/etc/atrium-worker/opencode`: owner-managed OpenCode config/auth directory. It can be a flat
  directory (config files plus `auth.json`/`opencode.db*`) or an XDG-layout root with
  `config/opencode` and `data/opencode`. Regular files are copied privately (0600) into each
  run's isolated XDG directories; `service.json`, logs, repos and symlinks are skipped.
- `/opt/atrium/bin/opencode`: owner-provided OpenCode binary (v2.x supported; accepted versions
  configured by `ATRIUM_WORKER_OPENCODE_ACCEPTED_VERSIONS`, default `2,0.15`).
- `/var/lib/atrium-worker`: persistent data (worker key, repos cache, worktrees, tmp, updates).
- Provider keys: pass variable **names** in `ATRIUM_WORKER_OPENCODE_SECRET_ENV` (for example
  `OPENAI_API_KEY,ANTHROPIC_API_KEY`) and provide the values through the container secret/env
  mechanism; they are passed only via the redacted secret-env channel.

## Local build/deploy without a cleanup service

`deploy-local.sh` is the portable local rebuild/replace path for Linux/WSL2/macOS Docker hosts
(Windows itself is not a worker host). It builds the image under one **stable local tag**
(`atrium-worker-local:local` by default), replaces the worker container, then removes the
previous image, older tags in the same local worker repository, dangling images and stale
builder cache, and runs `fstrim` best-effort. No background cleanup service, timer or scheduled
task is required.

```bash
ATRIUM_WORKER_ENV_FILE=/home/erik/atrium-worker/worker.env \
ATRIUM_WORKER_TOKEN_FILE=/home/erik/atrium-worker/worker.token \
ATRIUM_WORKER_OPENCODE_BIN=/usr/local/bin/opencode \
ATRIUM_WORKER_OPENCODE_CONFIG_DIR=/home/erik/atrium-worker/opencode-config \
ATRIUM_WORKER_BIND_ROOT=/home/erik/atrium-worker \
ATRIUM_WORKER_USER=1000:1000 \
ATRIUM_WORKER_VOLUME=atrium-worker-state \
bash deploy/worker/deploy-local.sh
```

On a plain host using the documented `Dockerfile` and `/etc/atrium-worker` layout only the
required paths are needed:

```bash
bash deploy/worker/deploy-local.sh
```

Options are listed by `--help`. The script never prints env/token contents; it refuses missing
env/token/OpenCode paths and does not remove containers before a successful build.

### WSL2 one-time sparse VHDX (no ongoing service)

On Windows/WSL2, make the distro disk sparse once so deleted Docker images and build caches free
space on the host drive automatically (`ext4` is mounted with `discard` and `fstrim` is
available):

```powershell
wsl --shutdown
wsl --manage Ubuntu-24.04 --compact
wsl --manage Ubuntu-24.04 --set-sparse true
```

Run `--compact` before `--set-sparse true` (a sparse VHDX cannot be compacted in place). If it
is already sparse, run `--set-sparse false`, then `--compact`, then `--set-sparse true`. Verify
with `Get-Item D:\wsl\Ubuntu-24.04\ext4.vhdx | Select-Object Length, Attributes` (`SparseFile`).
After that, deleting files or running `fstrim -av` inside WSL shrinks the VHDX automatically
without a scheduled task.

## Not included

- Release update artifact fetcher/signature verifier remain fail-closed in this image until the
  release pipeline injects a real verifier/fetcher (`deploy/wsl/P3-09-UPDATES.md`).
- `ATRIUM_WORKER_RUNTIME=fake` is available for CI/smoke only and advertises `opencode=fake`; it
  is not real OpenCode evidence.
