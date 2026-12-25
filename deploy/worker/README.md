# Atrium worker container notes

`Dockerfile` builds the Rust `atrium-worker` binary into a small Debian image with
`ca-certificates`, `git`, `bubblewrap` and a static HTML renderer. The worker still spawns the owner-provided OpenCode
binary per run; OpenCode and provider credentials are never baked into the image.

## Optional development tools

For a worker that verifies Atrium itself, first build and test the runtime image as
described in [the test inventory](../../docs/TESTING.md#linux-amd64-worker-image).
Use its unique local tag in `WORKER_IMAGE` below. Build the optional image with
an empty context, then check the new image before scheduling any work.

```bash
docker build --build-arg WORKER_IMAGE="$tag" \
  -t "atrium-tools:$rev" - < deploy/worker/Dockerfile.tools
python3 deploy/worker/smoke-toolchain.py "atrium-tools:$rev"
```

The development image adds the Rust compiler, Cargo, a linker, Node 24 and npm
from digest-pinned Linux images. The image build downloads Clippy and rustfmt once
for that exact Rust toolchain. The worker starts each command with an isolated
home. Rust executables are reachable without a per-run rustup configuration
on the default PATH and when `/usr/local/cargo/bin` comes first. The offline
check formats, lints, links and runs a Rust test and runs a Node test as the default non-root
user and UID 1000. Real project dependencies still need a registry or a local
cache. The image does not supply a database, credentials, or a browser.
Keep database-backed tests on isolated CI or development fixtures and never
provide a worker with the control-plane database URL.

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
  `config/opencode` and `data/opencode`. By default regular files are copied privately (0600) into each
  run's isolated XDG directories; `service.json`, logs, repos and symlinks are skipped.
- `/opt/atrium/bin/opencode`: owner-provided OpenCode binary (v2.x supported; accepted versions
  configured by `ATRIUM_WORKER_OPENCODE_ACCEPTED_VERSIONS`, default `2,0.15`).
- `/var/lib/atrium-worker`: persistent data (worker key, repos cache, worktrees, tmp, updates).
- Provider keys: pass variable **names** in `ATRIUM_WORKER_OPENCODE_SECRET_ENV` (for example
  `OPENAI_API_KEY,ANTHROPIC_API_KEY`) and provide the values through the container secret/env
  mechanism; they are passed only via the redacted secret-env channel.

## Persistent ChatGPT sign-in (optional)

Use this mode on a trusted worker running **OpenCode 2.5.1** with explicit `provider/model`
selections. Upgrade the Atrium server and desktop first. Use HTTPS between the worker,
server and desktop. The worker's registration needs `worker:heartbeat`.

1. Keep `ATRIUM_WORKER_DATA_DIR` on a writable, persistent volume private to this worker.
   The worker creates `openai-login/` there with mode `0700`. Preserve it on upgrades.
   Keep the existing owner configuration mount read-only. Exclude credentials from source,
   artifacts, diagnostics and shared backups.
2. Set `ATRIUM_WORKER_RUNTIME=opencode` and `ATRIUM_WORKER_OPENAI_OAUTH=1` in the worker
   service environment. Leave the switch off for other OpenCode versions. While the switch
   is on, the worker requires ChatGPT OAuth for `openai/` models. Remove OpenAI API keys
   and inline credentials from configuration. On a cold start, allow OpenCode to reach
   `https://models.opencode.ai` for models added after the bundled catalog. The worker waits
   up to 12 seconds for the selected model and checks the effective Codex endpoint before
   opening an OpenAI session. A missing model stops the job without a substitute.
3. Keep the DeepSeek key in the mounted OpenCode 2.5.1 `opencode.db` (including its WAL
   and SHM files when present), or allowlist `DEEPSEEK_API_KEY` in
   `ATRIUM_WORKER_OPENCODE_SECRET_ENV` and supply the value through your secret store.
   Only `<PROVIDER>_API_KEY` entries for other providers are supported in this mode.
   A matching explicit key takes precedence. Jobs receive the selected provider key only.
   Legacy JSON auth files, other providers' OAuth connections and the owner database are
   excluded from the copy. Keep the configuration and plugins free of embedded secrets.
4. After the worker starts, sign in to Atrium Desktop with the **owner password**.
   Open the notification bell, check the worker name and choose **Reconnect OpenAI**.
   Enter the one-time code only at `https://auth.openai.com/codex/device` and confirm
   the intended ChatGPT account. Device-code sign-in must be allowed on that account.
   The first login is required even if a different OpenCode profile is already connected.
5. Wait for confirmation in the notification center. Reconnecting leaves the task,
   attempts, loop scope and pause state unchanged. Review those separately before resuming.

The worker checks the connection every 30 seconds. OpenCode handles refresh and rotation.
The login process has its own profile, no project or prompt, and authenticated loopback
access. It supplies short-lived access to isolated jobs. A new login never switches a
running job to a different connection. Workloads running under the same OS identity can
still access that identity's files. Isolate workers by trust boundary; do not enable this
mode for untrusted projects or plugins.

The server holds each pending code in memory for up to ten minutes, bound to one worker
and the initiating owner session. Use one server process for this flow. Closing the panel
hides the code; reopen it in the same session and choose **Reconnect OpenAI** to continue.
After a timeout or restart, request a new code. A disabled button means the server has
no recent sign-in contact from that worker. Check its runtime version, persistent volume,
registration and opt-in setting. A temporary provider outage can also interrupt contact.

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

## Optional programmer guidance (AT-S15)

The image copies only `packages/atrium-modulator/src/` beside the worker executable.
There is no plugin package install or provider credential in the image. For a local binary
keep the same layout: `atrium-worker` next to `atrium-modulator/index.ts`, `profile.json`
and the other pinned source files. Keep this installation read-only for the worker account.

- `ATRIUM_WORKER_MODULATOR`: `off` (default), `shadow` (decision data only) or `enforce`
  (transient advice). Unknown modes disable it.
- `ATRIUM_WORKER_MODULATOR_KILL=1` overrides either active mode. Only unset, `0` and
  `false` permit activation. Settings are read when worker configuration is constructed.
- The accepted OpenCode versions still control normal worker compatibility. The extra
  guard requires CLI and server **2.5.1**, local authenticated managed runtime, explicit
  `programmer`, builder stage and exactly `deepseek/deepseek-flash` without a variant.
  The hook also checks the actual `build` or `ambient` agent and model. Audit, verify,
  QA and reviewer sessions are excluded. There is no model routing change.
- Matching runs stage digest-checked files under the private agent run root and pass
  `OPENCODE_CONFIG_CONTENT` to that process only. The worker preserves project
  permissions, instructions, provider settings and plugins. If the checkout has
  `opencode.json`, `opencode.jsonc`, a dot-prefixed equivalent or `.opencode`, the
  worker skips the modulator in **both** active modes. The same applies to an
  uncertain project boundary or explicit `OPENCODE_CONFIG`, `OPENCODE_CONFIG_DIR`
  or `OPENCODE_CONFIG_CONTENT` overrides in the forwarded environment. Look for
  `agent.modulator_skipped` with reason `project_configuration` in the run log.
  Leave the project policy in place. A missing or mismatched bundle is inert.
  Never add the modulator to the owner source.
- `run.log` signal `agent.modulator` contains decision metadata only. Loss of this
  optional evidence has no effect on task acceptance. See [AT-S15](../../docs/tasks/AT-S15.md)
  for bounds, trust assumptions, the local probe and replay.
