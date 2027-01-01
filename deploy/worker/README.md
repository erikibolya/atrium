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
from digest-pinned Linux images, plus checksum-pinned sccache 0.23.0 (amd64/arm64).
The image build downloads Clippy and rustfmt once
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

## Disk space and compiler cache

Upgrade the server before the worker. Older servers reject the new heartbeat field.
In **Ops → Workers → worker detail**, check the latest state, minimum available space
on the data, repository, worktree and temporary volumes, optional host reading, compiler
cache limit and estimated bytes removed by this worker process. These are logical file
sizes. Check host free space to confirm physical recovery. The host sampler separately
logs its own cleanup totals.

| State | Behavior |
|---|---|
| Normal | Claims enabled subject to server controls. Sweep at startup, after work drains and hourly when idle. |
| Clean | Below 80 GiB, drain to idle for cleanup, then retry cleanup at most once per minute while idle. |
| Stop | Below 40 GiB, suspend new claims and new verify/render stages. Existing work keeps its leases. |
| Unavailable | A required reading is missing, invalid or stale. Claims stay suspended until readings recover. |

Heartbeats continue while idle sweeps run. The guard checks again before a build;
a deferred build is an infrastructure failure. Claims resume automatically on recovery
if the server still permits them. Running processes can continue to allocate bytes:
size the reserve for peak concurrent writes and set a lower build capacity if needed.

- Set `ATRIUM_WORKER_DISK_CLEAN_GIB` and `ATRIUM_WORKER_DISK_STOP_GIB` to override
  the limits (integer GiB, `clean > stop > 0`). With both unset the native defaults
  are capped at 20% and 10% of each volume. Host samples always use fixed limits.
- `ATRIUM_WORKER_BUILD_CLEANUP=0` disables worker sweeps independently of admission.
  Use private, disjoint roots per worker. Only untracked run targets, orphaned
  executor directories and validated scratch Cargo targets in
  `<tmp_root>/tmp/opencode/*_target/debug` are eligible. The latter must be older
  than 24 hours (one hour under pressure). Cleanup checks lock files, age, links,
  source and database markers and limits the scan to 200,000 entries. Keep personal
  files out of build directories. The worker does not need the Docker socket.
- OpenCode and verify start with `CARGO_INCREMENTAL=0`. With a trusted `sccache`
  on `ATRIUM_WORKER_TOOLCHAIN_PATH`, the cache lives in `<tmp_root>/atrium-sccache`
  with a private Unix socket. `ATRIUM_WORKER_SCCACHE_GIB` defaults to 20; set it
  to 0 to disable the wrapper. Native Windows requires a dedicated
  `ATRIUM_WORKER_SCCACHE_PORT` (1024–65535, excluding 4226). Keep worker identities
  and caches separate across trust boundaries. Restart the cache daemon with
  the worker after changing its size.

### Measuring the physical disk behind WSL

Inside WSL, free space on the virtual disk can be much larger than the space
remaining on its backing drive. Use a dedicated, operator-writable directory on
the **volume containing the VHDX**, outside checkouts. Grant the guest read-only
access. For example, with an existing `D:\AtriumSpace` directory on that volume:

```powershell
atrium-worker.exe --disk-host D:\AtriumSpace --once
atrium-worker.exe --disk-host D:\AtriumSpace
```

The first invocation verifies publication. Keep the second running under the
operator's account using an approved supervisor. No worker credential is used.
The host locks the directory and atomically publishes `host-space.json` with
`sampled_at` (Unix seconds) and `free_bytes` every 30 seconds. An invalid existing
file is preserved and publication stops. Check the directory and restart the
publisher if the worker reports a missing reading. A reading older than 120 s
or more than 5 s in the future is rejected.

- For Docker set `ATRIUM_WORKER_HOST_SPACE_DIR=/mnt/d/AtriumSpace` on the
  **deployment script**. It mounts the entire directory read-only and sets
  `ATRIUM_WORKER_HOST_SPACE_FILE=/run/atrium-disk/host-space.json`. A single-file
  bind would retain the old inode. For native WSL use the worker variable with
  the absolute JSON path on a read-only mount. Verify that Ops reports host free
  space and that it updates. With the variable absent only guest space is measured.
- When Windows automount is disabled, prepare a private `~/.atrium-disk`
  directory (mode 0700) in the running distro as its ordinary default user.
  Add `--publish-wsl Ubuntu-24.04` to both sampler invocations. The embedded
  receiver needs `/usr/bin/python3`; it publishes a 0600 sample with that
  user's UID. Set `ATRIUM_WORKER_HOST_SPACE_DIR` to the absolute Linux
  directory for the read-only Docker mount, and use the same UID in the
  container. Check publication with `--once` first. The continuous publisher
  retries a failed mirror on the next sample. No TRIM permission is needed.
- Optional `--repo D:\src\Atrium` checks registered, unlocked Git worktrees
  immediately under the checkout's `.tools` directory at startup and hourly
  (every five minutes below 80 GiB). It checks Git tracking and ignore rules,
  Cargo markers, age and Cargo locks before removing `debug/build` and
  `debug/incremental` caches under `target`, `target/repair`, `target/desktop`
  and `apps/desktop/src-tauri/target`. Crates containing linked files are kept.
  **`--once --repo` performs cleanup.** Omit `--repo` for measurement only.
- Optional `--trim-wsl Ubuntu-24.04` observes the running distro once per
  minute and invokes `/usr/sbin/fstrim /` as WSL root after at least 4 GiB
  of guest free-space recovery, at most hourly per running sampler. This
  requires operator approval, a compatible sparse VHDX and discard support.
  It does not configure WSL, shut it down or compact the disk. Use only with
  a trusted distro and a continuous publisher. The guest cannot supply commands.

## Adding another project to an existing worker

One trusted worker can serve multiple projects without replacing its token. In
**Ops → Workers → worker detail → Project allowlist**, choose **Allow project**,
select one active project outside the current list whose loop is paused or
stopped, and type both the exact project name and worker name to confirm. The
action requires an interactive owner/admin session with CSRF; read-only or
service PATs cannot use it.

The picker follows cursor pages until all loops are loaded and shows each
candidate's project ID in the select list and confirmation step, so two projects
with the same name remain distinguishable. Adding the project does **not** start
its loop. First prepare the project's
clone repository under the worker's configured repository root for that project
id. Only after the clone is ready, start/resume the project loop separately in
Ops or Hub. The existing token keeps its secret, scopes and expiry, and the
worker keeps its registration and other projects. The next claim request
automatically uses the new allowlist. If the target loop is active or draining,
the worker is revoked, the token is revoked/expired/team-restricted or lacks
`worker:claim`, the action is refused without changing anything.

## Local build/deploy

`deploy-local.sh` is the portable local rebuild/replace path for Linux/WSL2/macOS Docker hosts
(Windows itself is not a worker host). It builds the image under one **stable local tag**
(`atrium-worker-local:local` by default), replaces the worker container, then attempts to
remove the previous image if unused. Docker-wide pruning and host-wide TRIM are outside
the worker deployment. Drain active work and obtain approval before replacing a live worker.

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
