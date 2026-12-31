# Atrium WSL2 worker bring-up runbook (P2-08)

Status: **templates and owner runbook delivered; live smoke pending** until the P2 vertical slice
runtime lands. See `README.md`, `SMOKE_RUNBOOK.md` and `SMOKE_EVIDENCE.md`. Read `SECURITY.md`
before installing anything.

This runbook describes a single-owner local deployment:

```
Windows host: desktop client / extension / editor only (NO Windows worker)
WSL2 Ubuntu 24.04 (native ext4 filesystem):
  - atrium-server.service (optional systemd template)  -> 127.0.0.1:8080
  - atrium-worker.service (systemd template)            -> scoped agent token only
  - Postgres 17 (Docker in WSL, loopback 127.0.0.1:5432) or another owner-managed instance
  - OpenCode binary + owner-managed provider auth       -> spawned per run by the worker
```

Server and worker never share a checkout, worktree root or service user. Nothing in this
directory is auto-installed: every host change below is an explicit owner action. Agents must not
modify `.wslconfig`, `/etc/wsl.conf`, systemd units, PATH, registry, scheduled tasks, firewall,
Docker daemon config or legacy containers without explicit owner approval.

---

## 1. Prerequisites (owner actions)

| Prerequisite | Check (in WSL) | Notes / owner action |
|---|---|---|
| WSL2 + Ubuntu 24.04 distro | `wsl.exe -l -v` on Windows; `lsb_release -ds` in WSL | Use a real Linux filesystem for checkout/roots. Never build or run worker roots from `/mnt/*`. |
| systemd enabled | `systemctl is-system-running` (or `systemctl --version`) | Requires `[boot] systemd=true` in `/etc/wsl.conf`; owner edits and restarts WSL (`wsl.exe --shutdown` or restart distro). Agents never edit `/etc/wsl.conf`. |
| Native checkout | `git -C <repo> status` on a path like `/srv/atrium/Atrium` or `$HOME/src/Atrium` | Clone/sync the Atrium repo inside WSL via git. `/mnt/<drive>` mounts are empty because automount is disabled; do not change that without approval. |
| Project-local toolchains | `scripts/toolchain.sh` or `.tools/linux-x64/` per `docs/TOOLCHAIN.md` §4.2/§5.2 | Rust stable project-local for building; Node 24 project-local; `git`, `bash`, `curl`, `python3` for smoke script; project toolchains under worker toolchain root or project `.tools/linux-x64`. Do not rely on host PATH edits. |
| Docker Engine in WSL (optional for Postgres 17; future renderer sandbox) | `docker version`, `docker info` | Native Docker Engine in WSL. Compose plugin may be absent (current host environment lacks it); runbook gives a `docker run` fallback and note for owner-approved plugin install. Leave legacy `agentatrium-db` (port 5433) untouched. |
| OpenCode binary + auth | `/opt/atrium/bin/opencode --version` | Owner-provided binary (copy/install from owner-managed location, e.g. existing `~/.local/bin/opencode`, into `/opt/atrium/bin/opencode`, 0755 root:root). Provider credentials/auth are owner-managed under `/etc/atrium-worker/opencode` (0700 dir / 0600 files, owned by worker service user) and are never committed, placed in env files, or logged. Exact version/config layout is pinned by P2-05. Real smoke waits for P2-05 + provider auth. |
| bubblewrap (P4-02 prerequisite) | `command -v bwrap` | Present on some WSL images; P2 uses process containment only (`DirectProcessSandbox`), not a full sandbox. Do not expect bwrap/Docker isolation in P2. |
| Service users | `id atrium-worker`, `id atrium-server` | Owner creates dedicated non-root users (see §3). They are templates; adjust names if you use different placeholders. |
| Ports free and loopback-only | `ss -ltnp` (look for 127.0.0.1:5432 and 127.0.0.1:8080) | Server defaults to `127.0.0.1:8080`; Postgres to `127.0.0.1:5432`. Do not open firewall ports or create `netsh portproxy` rules. Remote access belongs behind an owner-managed TLS reverse proxy later. |

### 1.1 `.wslconfig` recommendations (owner-applied, advisory only)

Put in `%UserProfile%\.wslconfig` on Windows **only with owner approval** (agents never edit it):

```ini
[wsl2]
# Size to roughly half of host RAM or less; leave headroom for Windows/desktop.
memory=8GB
processors=4
swap=4GB
localhostForwarding=true
# Optional on Windows 11 22H2+: mirrored networking lets Windows and WSL share loopback.
# networkingMode=mirrored
```

- Changing `.wslconfig` requires `wsl.exe --shutdown`, which terminates **all** WSL distros,
  running services and containers (including any legacy `agentatrium-db`). Do it only when the
  owner approves; never from scripts/agents.
- With default NAT networking, Windows reaches WSL-published ports on `localhost`
  (`localhostForwarding=true`), but WSL reaching a service bound to Windows `127.0.0.1` needs
  mirrored networking or the host IP. Keep server + worker + Postgres in the same WSL distro for
  the simplest loopback path.
- Size systemd `MemoryMax` (worker template uses 4G max / 3G high) below the WSL `memory=` budget,
  leaving room for Postgres/server/toolchains.

### 1.2 Keep WSL isolation (`/etc/wsl.conf` safety guidance)

The existing safety posture for this workstation is intentionally restrictive:

```ini
[automount]
enabled=false
[interop]
enabled=false
appendWindowsPath=false
```

- **Do not change these automatically.** `automount=false` prevents `/mnt/<drive>` mounts;
  `interop=false` prevents launching Windows `.exe` from WSL; `appendWindowsPath=false` keeps
  Windows tools out of Linux PATH. This is defense-in-depth for the worker: no host drives, no
  Windows binaries, no `/mnt/*` performance/case/symlink surprises.
- Consequences: check out/build the repo on the native WSL filesystem; install project-local
  Rust/Node/OpenCode inside WSL; the worker cannot call `powershell.exe`/`docker.exe`; smoke
  scripts must run inside WSL with Linux tools.
- Enabling systemd requires the owner to add `[boot] systemd=true` under the same file and restart
  the distro. Agents must not edit it; ask the owner if `systemctl` reports "System has not been
  booted with systemd as init system".

### 1.3 Holder / start-at-logon notes (WSL lifecycle)

WSL2 distros can stop when no WSL session/process keeps them alive, which stops systemd units and
makes the worker go offline. The owner decides how to keep the worker available during dogfooding:

1. **Manual holder terminal (recommended default, no host changes):** keep a WSL session or
   terminal open (or run `wsl.exe -d Ubuntu-24.04` in a terminal) while working. Start units with
   `sudo systemctl start atrium-worker.service`; `systemctl enable` is optional while using a
   holder.
2. **Holder command (owner-run):** `wsl.exe -d Ubuntu-24.04 -- sleep infinity` in a minimized
   terminal, or `wsl.exe -d Ubuntu-24.04 -- systemd-run --scope ...`; closing/killing it may let
   WSL idle out. Do not run headless holder loops from agents.
3. **Start at Windows logon (owner-created only):** an owner may create a Windows Task Scheduler
   "At log on" task that runs `wsl.exe -d Ubuntu-24.04 -u root -- systemctl start
   atrium-server.service atrium-worker.service` (or `wsl.exe -d Ubuntu-24.04 -- true` to boot the
   distro so enabled units start). Agents and these scripts never create scheduled tasks, startup
   entries, registry keys or services. Verify with `wsl.exe -d Ubuntu-24.04 -- systemctl
   is-active atrium-worker.service`. Note WSL distro idle termination (`vmIdleTimeout` in newer
   WSL settings) may still stop background services when no session/holder is active.
4. **Graceful stop before `wsl --shutdown`:** `systemctl stop atrium-worker.service` (SIGTERM;
   stops claiming, cancels active runs/leases). Do not run `wsl --shutdown` while leases are active
   unless testing recovery; it also stops legacy containers.

---

## 2. Directory layout and permissions

Recommended layout (paths are placeholders; keep server and worker roots separate and on native
Linux storage):

| Path | Owner:Group | Mode | Contents |
|---|---|---|---|
| `/opt/atrium/bin/` | root:root | 0755 | `atrium-server`, `atrium-worker`, `atrium-cli`, `opencode` release binaries |
| `/etc/atrium-server/server.env` | `atrium-server:atrium-server` | 0600 | Server env incl. `DATABASE_URL` (secret; never committed) |
| `/etc/atrium-worker/worker.env` | `root:atrium-worker` | 0640 | Non-secret worker config (template `worker.env.example`) |
| `/etc/atrium-worker/worker.token` | `atrium-worker:atrium-worker` | 0600 | Single-line scoped agent token `atr_agt_...` (never committed/printed) |
| `/etc/atrium-worker/opencode/` | `atrium-worker:atrium-worker` | 0700 dir, 0600 files | Owner-managed OpenCode config/provider auth (P2-05 layout; never committed) |
| `/var/lib/atrium-server/` | `atrium-server:atrium-server` | 0750 (data 0700) | Server state/artifacts root (P2-07 artifact root will live here) |
| `/var/lib/atrium-worker/` | `atrium-worker:atrium-worker` | 0750 | Worker root |
| `/var/lib/atrium-worker/data/` | `atrium-worker` | 0700 | Worker data dir (stable `worker_key`, local state) |
| `/var/lib/atrium-worker/repos/` | `atrium-worker` | 0750 | Per-project base repositories/clone cache |
| `/var/lib/atrium-worker/worktrees/` | `atrium-worker` | 0750 | One worktree per task run (`worktrees/{project}/task-{task}/run-{run}` policy) |
| `/var/lib/atrium-worker/tmp/` | `atrium-worker` | 0700 | Run temp/HOME/XDG/cache/artifact staging; cleaned per run |
| `/var/lib/atrium-worker/toolchains/` | `atrium-worker` | 0755 | Optional worker-owned toolchains (`toolchains/bin`, project-local toolchains) |

Owner setup example (review names/paths; never run blindly):

```bash
sudo useradd --system --home-dir /var/lib/atrium-worker --shell /usr/sbin/nologin atrium-worker
sudo useradd --system --home-dir /var/lib/atrium-server --shell /usr/sbin/nologin atrium-server
sudo install -d -o root -g root -m 0755 /opt/atrium/bin
sudo install -d -o atrium-server -g atrium-server -m 0750 /var/lib/atrium-server
sudo install -d -o atrium-server -g atrium-server -m 0700 /var/lib/atrium-server/artifacts
sudo install -d -o atrium-worker -g atrium-worker -m 0750 \
  /var/lib/atrium-worker /var/lib/atrium-worker/repos /var/lib/atrium-worker/worktrees \
  /var/lib/atrium-worker/toolchains
sudo install -d -o atrium-worker -g atrium-worker -m 0700 \
  /var/lib/atrium-worker/data /var/lib/atrium-worker/tmp
sudo install -d -o root -g atrium-worker -m 0750 /etc/atrium-worker
sudo install -d -o atrium-server -g atrium-server -m 0700 /etc/atrium-server
sudo install -d -o atrium-worker -g atrium-worker -m 0700 /etc/atrium-worker/opencode
```

**Secret file permissions (mandatory):**

```bash
# Server env (contains DB password):
sudo install -m 0600 -o atrium-server -g atrium-server deploy/wsl/server.env.example /etc/atrium-server/server.env
sudoedit /etc/atrium-server/server.env            # replace CHANGE_ME placeholders

# Worker non-secret env (no token/secrets!):
sudo install -m 0640 -o root -g atrium-worker deploy/wsl/worker.env.example /etc/atrium-worker/worker.env
sudoedit /etc/atrium-worker/worker.env            # review paths/URLs; keep secrets out

# Agent token file: create empty 0600, fill via owner-approved no-echo method:
sudo install -m 0600 -o atrium-worker -g atrium-worker /dev/null /etc/atrium-worker/worker.token
# (write token later per §4.3; never echo it into shell history or logs)
stat -c '%a %U:%G %n' /etc/atrium-worker/worker.token /etc/atrium-server/server.env /etc/atrium-worker/worker.env
# Expected: 600 atrium-worker:atrium-worker, 600 atrium-server:atrium-server, 640 root:atrium-worker

# Compose env (owner-only file outside the repo; never commit; mode 0600):
install -d -m 0700 "$HOME/.config/atrium"
install -m 0600 deploy/wsl/compose.env.example "$HOME/.config/atrium/compose.env"
# edit "$HOME/.config/atrium/compose.env" placeholders
```

The worker refuses group/world-readable token files (P2-02). Do not use symlinks for token/env
files. Token rotation: create a new mode-0600 file and `mv`/`install` it over the old one, then
restart the worker.

---

## 3. Build/install binaries (native WSL checkout)

Use the project-local Linux toolchain per `docs/TOOLCHAIN.md` §4.2 inside the native WSL checkout
(`/mnt/*` is not available/advised). CI is the authoritative build gate; local builds are for
dogfooding/smoke.

```bash
cd /srv/atrium/Atrium          # native ext4 checkout (example path)
export ATRIUM_REPO_ROOT="$PWD"
# Use project-local rustup/cargo from .tools/linux-x64 per docs/TOOLCHAIN.md; do not edit PATH globally.
cargo build --locked --release -p atrium-server -p atrium-worker -p atrium-cli

sudo install -m 0755 -o root -g root target/release/atrium-server /opt/atrium/bin/atrium-server
sudo install -m 0755 -o root -g root target/release/atrium-worker /opt/atrium/bin/atrium-worker
sudo install -m 0755 -o root -g root target/release/atrium-cli    /opt/atrium/bin/atrium-cli

# Owner-provided OpenCode (example: copy the owner's existing binary; version is pinned by P2-05):
sudo install -m 0755 -o root -g root "$HOME/.local/bin/opencode" /opt/atrium/bin/opencode
/opt/atrium/bin/opencode --version
```

Notes:
- `ProtectHome=yes` in the systemd units hides `/home`, so binaries/configs referenced by the
  services must live under `/opt/atrium`, `/etc/atrium-*` and `/var/lib/atrium-*`.
- No Rust/Node global installs, no PATH/profile edits. `DOTNET_ADD_GLOBAL_TOOLS_TO_PATH=false` is
  enforced by the P2-04 runner environment policy for child toolchains.
- The worker binary is currently a P0 stub in the repository at the time of writing; live worker
  steps require P2-02..P2-06 to land. `smoke.sh` detects and reports this as **BLOCKED** rather
  than pretending success.

---

## 4. Postgres, server and auth bootstrap

### 4.1 Local Postgres 17 (Docker in WSL)

Option A — loopback compose template (`deploy/wsl/compose.yaml`):

```bash
cd /srv/atrium/Atrium/deploy/wsl
install -d -m 0700 "$HOME/.config/atrium"
install -m 0600 compose.env.example "$HOME/.config/atrium/compose.env"
# edit "$HOME/.config/atrium/compose.env": replace CHANGE_ME placeholders with a strong local password
COMPOSE_ENV="$HOME/.config/atrium/compose.env"
docker compose --env-file "$COMPOSE_ENV" up -d --wait postgres
docker compose --env-file "$COMPOSE_ENV" ps
docker compose --env-file "$COMPOSE_ENV" logs -f postgres
# down (keeps data): docker compose --env-file "$COMPOSE_ENV" down
```

- Requires the Docker Compose plugin; if `docker compose` is unavailable in WSL (current host
  note in `docs/TOOLCHAIN.md`), either ask the owner to install the plugin or use Option B.
- The template binds `127.0.0.1:${ATRIUM_DB_PORT:-5432}:5432` (loopback only), uses container
  `atrium-postgres-wsl` and volume `atrium-postgres-wsl-data`. It never touches legacy
  `agentatrium-db` (port 5433) or the root `compose.yaml` volume.

Option B — plain Docker Engine fallback without compose plugin (owner-run):

```bash
# Choose a strong local password; avoid echoing it into shared logs.
docker volume create atrium-postgres-wsl-data
docker run -d --name atrium-postgres-wsl --restart unless-stopped \
  -p 127.0.0.1:5432:5432 \
  -e POSTGRES_USER=atrium -e POSTGRES_DB=atrium_dev -e POSTGRES_PASSWORD='CHANGE_ME_LOCAL_DB_PASSWORD' \
  -v atrium-postgres-wsl-data:/var/lib/postgresql/data \
  --health-cmd 'pg_isready -U atrium -d atrium_dev' --health-interval 5s --health-timeout 3s --health-retries 20 \
  postgres:17-alpine postgres -c timezone=UTC
docker ps --filter name=atrium-postgres-wsl
```

Option C — existing repository root `compose.yaml` / Windows Docker Desktop: fine for dev, but
root compose publishes Postgres on all interfaces by default and the Windows daemon may not be
running. Prefer loopback-bound `deploy/wsl/compose.yaml` in WSL. If port 5432 is taken, override
`ATRIUM_DB_PORT` and update `DATABASE_URL` consistently.

### 4.2 Server configuration and start

```bash
sudo install -m 0600 -o atrium-server -g atrium-server deploy/wsl/server.env.example /etc/atrium-server/server.env
sudoedit /etc/atrium-server/server.env
# ensure DATABASE_URL matches Postgres user/password/db/port, ATRIUM_BIND=127.0.0.1:8080
```

Server config keys currently implemented (P1-01 `ServerConfig`): `DATABASE_URL` (required),
`ATRIUM_BIND` (default `127.0.0.1:8080`), `ATRIUM_PUBLIC_URL` (optional), `RUST_LOG`,
`ATRIUM_DEV_INSECURE_COOKIES` (local loopback development only). P2-07 will add artifact root,
upload size caps and lease-recovery interval keys; when it lands, document them here and keep
paths under `/var/lib/atrium-server` (or extend `ReadWritePaths=` in `atrium-server.service`).

Start options:
- **Foreground dev (no systemd install):** source the 0600 env file as the service user in a
  non-interactive shell (never pass `DATABASE_URL` on the command line/env args; no shell tracing):
  ```bash
  sudo -u atrium-server bash -c 'set -a; . /etc/atrium-server/server.env; set +a; exec /opt/atrium/bin/atrium-server'
  ```
  Migrations are embedded in the binary and run automatically at server startup (P1-01).
- **Systemd template (optional, owner-approved):**
  ```bash
  sudo install -m 0644 deploy/wsl/atrium-server.service /etc/systemd/system/atrium-server.service
  sudo systemctl daemon-reload
  sudo systemctl enable --now atrium-server.service
  systemctl status atrium-server.service
  journalctl -u atrium-server.service -f
  ```
  The unit is a template; review `User=`, paths, limits before installing. It is not auto-installed.

Verify health (no secrets in responses):

```bash
curl -fsS http://127.0.0.1:8080/health/live      # {"status":"ok"}
curl -fsS http://127.0.0.1:8080/health/ready     # {"status":"ready"}; 503 if Postgres/migrations not ready
```

Loopback binding is deliberate; do not expose port 8080 or 5432 to LAN. For cookie login over
plain `http://127.0.0.1` in local dev only, set `ATRIUM_DEV_INSECURE_COOKIES=true` in
`server.env` and restart; leave it off for anything non-loopback and use HTTPS reverse proxy or
bearer tokens instead. Never change firewall/portproxy automatically.

### 4.3 Bootstrap owner, PAT and agent token (P1/P2 endpoints)

The API base is `/api/v1`; errors use the typed envelope; tokens are shown once and never
retrievable later.

1. **Bootstrap the single owner (one-time, local entry).** P1-03 exposes the reusable
   `bootstrap_owner` library entry and refuses if an owner exists/weak password/duplicate email.
   P2-07 adds the documented CLI/local entry (`bootstrap-owner`, routed to the local server
   binary/library per P2-07 handoff). **Pending P2-07 CLI wiring**, use the owner-approved local
   bootstrap entry; the password is prompted interactively with no echo (never put it in shell
   args/env/history and never insert rows into Postgres manually). Once P2-07 lands, run the
   documented `atrium-cli bootstrap-owner` (or server subcommand) locally on the WSL host.
2. **Login (session cookie + CSRF) for initial project/token setup.** `POST /api/v1/auth/login`
   with JSON `{"email":"owner@example.invalid","password":"<owner password>"}` (prompt/read
   carefully; keep password out of shell history/args). Response sets `atrium_session` (HttpOnly)
   and `atrium_csrf` cookies and returns `csrf_token`; unsafe cookie requests require the
   `X-CSRF-Token` header. Over plain http loopback this requires the local-dev server flag above,
   or use an HTTPS reverse proxy. Example pattern (do not paste real passwords into files inside
   the repo):
   ```bash
   umask 077
   # Read password without echo; temp files are mode 600 outside the repo.
   COOKIE_JAR="$(mktemp)"; chmod 600 "$COOKIE_JAR"
   LOGIN_RESP="$(mktemp)"; chmod 600 "$LOGIN_RESP"
   read -rsp 'Owner password: ' OWNER_PW; echo
   # build login JSON via python stdin so password is not in argv:
   LOGIN_BODY="$(mktemp)"; chmod 600 "$LOGIN_BODY"
   python3 -c 'import json,sys; print(json.dumps({"email":sys.argv[1],"password":sys.stdin.read()}))' \
     'owner@example.invalid' > "$LOGIN_BODY" <<< "$OWNER_PW"
   unset OWNER_PW
   curl -sS -c "$COOKIE_JAR" -H 'Content-Type: application/json' --data-binary @"$LOGIN_BODY" \
     http://127.0.0.1:8080/api/v1/auth/login > "$LOGIN_RESP"
   rm -f "$LOGIN_BODY"
   CSRF="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["csrf_token"])' "$LOGIN_RESP")"
   rm -f "$LOGIN_RESP"
   ```
   (Treat `$CSRF`/cookies as secrets; clean up temp files. `smoke.sh` automates this flow when
   `ATRIUM_SMOKE_SESSION_FLOW=1`.)
3. **Create the project.** `POST /api/v1/projects` (session cookie + CSRF, or owner PAT with
   `project:write`). Fields include `name`, `slug` (lowercase kebab), `default_branch` (`dev`),
   `repository_url` (git URL or local `file:///...` path for the smoke test repo),
   `verify_command` (e.g. `bash scripts/verify.sh`), `review_policy`
   (`human_approval` default, or `full_autonomy` for the automerge smoke path), optional
   `description`/`settings`. Record the returned project `id`.
4. **Create a PAT for smoke/automation.** `POST /api/v1/tokens` (session cookie + CSRF; PAT
   self-service also supports a PAT with `token:manage`/`ops:admin`). Request body:
   `{"name":"atrium-smoke","scopes":[...],"project_ids":["<project_id>"],"read_only":false}`
   with non-worker scopes sufficient for the flow: `project:read`, `project:write`, `task:read`,
   `task:write`, `task:queue`, `task:review`, `run:read`, `run:write`, `run:cancel`,
   `events:read`, `artifact:read`, `artifact:write`, and `token:manage` (needed to create/rotate
   agent tokens without a session; omit if using only session token management). Response `token`
   (`atr_pat_...`) is shown once: write it straight to a mode-0600 file (e.g.
   `install -m 600 /dev/null "$HOME/.config/atrium/smoke.pat"`), never echo/commit. Use
   `Authorization: Bearer <pat>` on `/api/v1` routes; never in query strings/URLs.
   **Note:** PAT `project_ids` allowlist is non-empty and required; for the full clean-DB
   session flow, create the project with the owner session before creating the scoped PAT.
5. **Create the worker's agent token.** `POST /api/v1/agent-tokens` (session cookie + CSRF, or a
   PAT with `token:manage`; caller must be global owner/admin or project manager of every
   allowlisted project). Body:
   ```json
   {
     "name": "wsl-worker-1",
     "scopes": [
       "worker:register", "worker:heartbeat", "worker:claim", "worker:lease",
       "worker:events", "worker:result", "worker:execute"
     ],
     "project_ids": ["<project_id>"]
   }
   ```
   Prefer granular scopes. Add `worker:update` for managed update claims and reports;
   this scope cannot schedule or approve releases. Response `token` is shown once. Write it directly to
   `/etc/atrium-worker/worker.token` owned by `atrium-worker` mode 0600 (no echo to terminal/logs;
   never put it in `worker.env`). Rotate with `POST /api/v1/agent-tokens/{id}/rotate`; revoke with
   `DELETE /api/v1/agent-tokens/{id}`. Agent tokens are accepted **only** on `/api/v1/worker/*`;
   the server rejects them elsewhere (`403 insufficient_scope`). PAT/session are rejected on
   worker routes; workers never use Postgres or other workers directly.

---

## 5. Worker configuration, registration and systemd

### 5.1 Configuration and repository mapping

`worker.env.example` shows the deployment contract env keys consumed by the P2-02 worker config
loader (keep `worker.env.example`, `smoke.sh`, and this runbook synchronized):

- Server URL (`https://` for Holly or loopback `http://127.0.0.1:8080` for local dev; public
  roots verified with the compiled-in Mozilla CA store), worker name, token file path (0600),
  data/repo/worktree/tmp roots, toolchain PATH allowlist, OpenCode binary/config dir, accepted
  OpenCode versions (`ATRIUM_WORKER_OPENCODE_ACCEPTED_VERSIONS`, default `2,0.15`), optional
  allowlisted secret env names (`ATRIUM_WORKER_OPENCODE_SECRET_ENV`), hardware-derived capacity
  (optional `ATRIUM_WORKER_CAPACITY` override may only lower the `1..=12` recommendation) and a
  separate heavy build/verify cap (`ATRIUM_WORKER_BUILD_CAPACITY`, default 2, `1..=12`),
  [disk thresholds, physical host sampler and compiler cache](../worker/README.md#disk-space-and-compiler-cache), poll/
  heartbeat/lease hints, update env keys (`ATRIUM_WORKER_UPDATE_*`), `RUST_LOG`.

  OpenCode versions (`ATRIUM_WORKER_OPENCODE_ACCEPTED_VERSIONS`, default `2,0.15`), optional worker
  default model (`ATRIUM_WORKER_OPENCODE_MODEL`; alias `ATRIUM_WORKER_DEFAULT_MODEL`, used only
  when the selected agent/role has no model and never as a silent fallback for an unavailable
  selected model), optional allowlisted secret env names (`ATRIUM_WORKER_OPENCODE_SECRET_ENV`),
  capacity, poll/heartbeat/lease hints, update env keys (`ATRIUM_WORKER_UPDATE_*`), `RUST_LOG`.
- The worker persists a stable local `worker_key` under `data/`; re-registration with the same
  token+`worker_key` is idempotent and returns the same `worker_id`.
- Project repository mapping: project `repository_url` (for local smoke, a `file:///...` git repo
  with a `dev` branch) is cloned/used under `ATRIUM_WORKER_REPO_ROOT/<project_id>`; P2-03 owns the
  exact base-repo cache/layout and optional P2 config mapping. One worktree per task run is
  created under `ATRIUM_WORKER_WORKTREE_ROOT` (e.g. `worktrees/{project}/task-{task}/run-{run}`),
  never in the server checkout or a shared tree. Offline/local repositories are the P2 default;
  missing base branch/repo is a typed infrastructure failure, not a task attempt.
- `ATRIUM_WORKER_OPENCODE_BIN`/`CONFIG_DIR`: owner-provided binary and auth directory. The
  adapter detects OpenCode version/health (v2.5 API `/api/info`, `/api/session`, `/api/event` and
  legacy fallbacks), spawns OpenCode per run with isolated run-scoped XDG config/data/cache/state
  dirs and minimal env, injects a random per-process `OPENCODE_SERVER_PASSWORD` for v2 Basic auth
  and privately copies owner config/auth/DB files (mode 0600; `service.json`, logs, repos and
  symlinks excluded). Provider API keys can be forwarded only by name through
  `ATRIUM_WORKER_OPENCODE_SECRET_ENV` (values stay in the owner-managed service environment,
  never in `worker.env`). Mismatches/offline are reported as infrastructure failures. OpenCode is
  spawned per run; there is deliberately no persistent `atrium-opencode.service` unit. The
  deterministic fake runtime (`ATRIUM_WORKER_RUNTIME=fake`) advertises `opencode.version=fake`
  and is for CI/smoke only, never real OpenCode evidence.
- Ordinary startup can poll update jobs but cannot install a signed release. Stop the
  worker before scheduling. Follow [P3-09](P3-09-UPDATES.md) for the Linux launcher,
  Ed25519 verification, HTTPS source, exact job and separate release/restart approvals.
  Use `--launch-managed --check-config` for managed preflight. Approval variables
  on an ordinary start or incomplete managed settings cause exit 3.

### 5.2 Registration/heartbeat/claim (P2-02 protocol)

On start the worker registers with `POST /api/v1/worker/register` (Bearer agent token,
`X-Atrium-Protocol: 1`), persists `worker_id`, heartbeats (`/api/v1/worker/heartbeat`), polls
claims (`/api/v1/worker/claim`), renews leases (`/api/v1/worker/leases/{lease_id}/heartbeat` or
`/extend`), streams events (`/api/v1/worker/commands/{command_id}/events`) and submits idempotent
results (`/api/v1/worker/commands/{command_id}/result`). Registration advertises capabilities
(OpenCode version, git/toolchains, sandbox modes, capacity) and reports build commit; heartbeat
exposes stale-build state. Project allowlist is enforced by the token/worker binding; paused or
draining project loops (`/api/v1/projects/{project_id}/loop/pause|resume|drain`) stop claims
(P2 minimal claim gating; full supervisor P3-01). Verify worker health via server events/worker
read model once P2-02/P2-07 expose it; `GET /api/v1/workers` is admin/ops scoped.

### 5.3 Install and operate the systemd worker (owner-approved)

```bash
# Review placeholders in atrium-worker.service and install (owner action):
sudo install -m 0644 deploy/wsl/atrium-worker.service /etc/systemd/system/atrium-worker.service
sudo systemd-analyze verify /etc/systemd/system/atrium-worker.service   # if available
sudo systemctl daemon-reload
sudo systemctl enable --now atrium-worker.service
systemctl status atrium-worker.service
journalctl -u atrium-worker.service -f
```

What the unit does:
- Runs as non-root `atrium-worker` with `WorkingDirectory=/var/lib/atrium-worker`,
  `EnvironmentFile=/etc/atrium-worker/worker.env` (non-secret), `ExecStart=/opt/atrium/bin/atrium-worker`.
- `Restart=always`, `RestartSec=5`, bounded by `StartLimitIntervalSec=120`/`StartLimitBurst=10`.
  `RestartPreventExitStatus=3` leaves the service stopped on configuration, permanent
  authentication, revocation, protocol or update receipt errors. Resolve the cause and
  inspect any pending installation before starting manually. Exit 4 signals a runtime
  transport failure. Exit 75 requests restart after the terminal ACK, successful
  control heartbeat and local commit. Confirm the new registration separately.
  `systemctl stop` leaves the service stopped.
- Resource limits `MemoryMax=4G`, `MemoryHigh=3G`, `CPUQuota=200%`, `TasksMax=512`,
  `LimitNOFILE=65536` (adjust to `.wslconfig` and workload).
- Hardening `NoNewPrivileges=yes`, `PrivateTmp=yes`, `ProtectSystem=strict`, `ProtectHome=yes`,
  `ReadWritePaths=/var/lib/atrium-worker`, `StateDirectory`, `UMask=0077`, etc. See `SECURITY.md`
  for why `MemoryDenyWriteExecute`/`RestrictNamespaces` are not set (JIT toolchains/future
  bubblewrap). `ProtectHome=yes` hides `/home` — keep binaries/configs out of home.
- Graceful stop/restart: SIGTERM triggers worker shutdown (stop claiming, cancel active
  commands/leases, abort OpenCode process groups, exit) within `TimeoutStopSec=60`; then systemd
  sends SIGKILL. For maintenance, optionally pause/drain the project loop first
  (`POST /api/v1/projects/{id}/loop/pause` / `/drain`), stop the worker, perform work, start it,
  then resume. If a worker is killed abruptly, the server's lease-expiry recovery marks the run
  infrastructure failure and requeues without consuming a task attempt (P2-01).
- Logs go to journald (stdout/stderr) with redaction; query `journalctl -u atrium-worker
  --since "1 hour ago"`, `journalctl -u atrium-worker -f`. Do not enable trace/body logs that
  could print headers; never log token files. Journald handles rotation; no repo log files.

### 5.4 Server/worker dev layout without systemd

For local dev/smoke before installing units:
- Postgres: `deploy/wsl/compose.yaml` `postgres` service (or `docker run` fallback) on
  `127.0.0.1:5432`.
- Server: foreground `atrium-server` with `/etc/atrium-server/server.env` (or container-dev
  profile: `docker compose --env-file "$HOME/.config/atrium/compose.env" --profile container-dev up -d --build server` — dev
  template only; keep host port bound to 127.0.0.1).
- Worker: foreground `atrium-worker` as the current user/worker account with temp roots and a
  temp 0600 token/env file created by `smoke.sh`, or with `/etc/atrium-worker/worker.env` via
  `set -a; . /etc/atrium-worker/worker.env; set +a; exec /opt/atrium/bin/atrium-worker` as
  `atrium-worker`. Keep server and worker roots separate. `smoke.sh` runs the worker foreground
  by default; systemd mode requires `ATRIUM_SMOKE_ALLOW_SYSTEMCTL=1` (owner approval).

---

## 6. Backup and restore (local/WSL)

P2 does not yet have the full P4-01 artifact store/retention or P7 backup automation; the
following is the owner procedure for local data now. Backups are secret material: store them
outside the repo in a 0700 directory (and encrypt at rest when copied off-host). Never commit or
upload backups unencrypted.

**Postgres (source of truth: projects, tasks, runs, events, audit, tokens hashed):**

```bash
BACKUP_DIR="$HOME/atrium-backups"   # outside repo, not /mnt/*
install -d -m 0700 "$BACKUP_DIR"
STAMP="$(date -u +%Y%m%dT%H%M%SZ)"
docker exec atrium-postgres-wsl pg_dump -U atrium -d atrium_dev --format=custom \
  > "$BACKUP_DIR/atrium-db-$STAMP.dump"
chmod 600 "$BACKUP_DIR/atrium-db-$STAMP.dump"
# also checksum:
sha256sum "$BACKUP_DIR/atrium-db-$STAMP.dump" > "$BACKUP_DIR/atrium-db-$STAMP.dump.sha256"
```

Restore (owner-approved; use a clean database/target, never overwrite production blindly):

```bash
# stop server so no writes occur
sudo systemctl stop atrium-server.service
# recreate/restore into clean DB (example local dev DB):
docker exec -i atrium-postgres-wsl createdb -U atrium -O atrium atrium_restore
docker exec -i atrium-postgres-wsl pg_restore -U atrium -d atrium_restore --clean --if-exists \
  < "$BACKUP_DIR/atrium-db-$STAMP.dump"
# point server.env DATABASE_URL at atrium_restore (or restore into atrium_dev after owner review),
# start server, verify /health/ready and audit/events; keep old DB until verified.
sudo systemctl start atrium-server.service
curl -fsS http://127.0.0.1:8080/health/ready
```

**Artifacts:** P2-07 has only minimal artifact upload basics under the server artifact root
(`/var/lib/atrium-server/artifacts` once landed). Back it up consistently with the DB (quiesce
server writes or accept a documented window) into the 0700 backup dir, record file counts/hashes,
and verify hashes on restore; full content-addressed backup/restore drill is P4-01/P7 scope. Do
not back up worker worktrees/repos as durable state.

**Worker:** preserve owner-managed configuration and `worker_key`. Restore the current
token with mode 0600 or reissue a lost token via `/api/v1/agent-tokens`. For a managed
installation preserve the entire update root, including receipts. Never restore an
older selection to reuse an approval. Follow [activation and recovery](P3-09-UPDATES.md#activation-and-recovery)
before restarting and confirming registration and heartbeat.

---

## 7. Upgrade and self-update policy

- **Manual upgrade is the default.** For one owner-approved Linux worker release use
  [P3-09](P3-09-UPDATES.md) instead of replacing the fixed launcher during delivery.
  Adapter and dependency files are verified and retained; provisioning compatible
  tools remains an owner action. The steps below cover manual upgrades.
- **Pre-upgrade:** pause/drain project loops (`/api/v1/projects/{id}/loop/pause` or `/drain`),
  wait for active runs to finish (or accept lease recovery), gracefully stop worker
  (`systemctl stop atrium-worker`), stop server after backup (§6), record the current build
  commits (`atrium-server`/`worker`/`cli` versions + build commit env). Leave `main` untouched;
  never force-push/force-merge.
- **Upgrade:** owner pulls the reviewed `dev` commit in the native WSL checkout, rebuilds with the
  project-local toolchain (`cargo build --locked --release ...`), installs binaries atomically
  (`install` to temp file in `/opt/atrium/bin` then `mv`), updates unit/env templates only when
  changed and reviewed (`systemctl daemon-reload`), reloads migrations by starting the server
  (embedded migrations are forward-only), validates `/health/ready`, restarts worker, verifies
  registration/heartbeat and that `stale_build` clears. Set `ATRIUM_EXPECTED_COMMIT`
  on the server to the full reviewed commit before starting it.
- **OpenCode pin:** worker advertises the OpenCode version; version mismatch/offline is a typed
  infrastructure failure (never consumes task attempts). Upgrade OpenCode intentionally and
  rerun the adapter smoke; never silently mix binary versions.
- **Rollback:** keep the previous binaries and pre-upgrade DB backup; stop services, restore
  binaries (and DB only if schema migration requires it and owner approves), restart server then
  worker, confirm health/registration. Record upgrade/rollback in `SMOKE_EVIDENCE.md` or ops notes
  (no secrets).

---

## 8. Cleanup of worktrees, temp and artifacts

- **One worktree per task run** under `ATRIUM_WORKER_WORKTREE_ROOT`; task branches are reused/
  synced only when clean. **Dirty or conflicting worktrees/branches stay untouched for the
  builder** — never delete/reset/force them automatically. Clean completed run worktrees are
  removed by P2-03/P2-06 cleanup policy; stale cleanup commands from P2-03 are bounded to the
  configured root and safe-path validated.
- **Manual owner cleanup (only when the worker is stopped and no task run is active):**
  identify clean stale worktrees with `git worktree list` in the worker base repo / bounded
  `find /var/lib/atrium-worker/worktrees -maxdepth 3 -type d`; remove only clean task worktrees
  under the worker root with `git worktree remove`/`git branch -d` (never `-D`, never outside
  `/var/lib/atrium-worker`, never follow symlinks, never touch `/var/lib/atrium-worker/repos`
  base repos unless intentionally rebuilding cache). If unsure, preserve and report to the owner.
- **Temp/run directories:** under `ATRIUM_WORKER_TMP_ROOT` per run; cleaned by the worker after
  each run (including isolated HOME/XDG/cache/artifact staging). Leftovers from crashed runs can
  be inspected by the owner; remove only paths under `/var/lib/atrium-worker/tmp` older than the
  last known run. `systemd-tmpfiles` is not configured by these templates.
- **Artifacts:** server-owned under `/var/lib/atrium-server/artifacts` (P2-07 basics; full
  retention/quota/cleanup is P4-01/P7). Delete only via server/API/owner-approved maintenance with
  DB metadata consistency; never delete outside the artifact root. Never wipe Postgres volumes
  (`docker compose down -v`) without explicit owner approval and a verified backup.

---

## 9. Troubleshooting

| Symptom | Likely cause | Resolution |
|---|---|---|
| `/mnt/<drive>` empty, repo invisible | `automount.enabled=false` / native FS isolation | Use a native WSL checkout (git clone/sync). Do not edit `/etc/wsl.conf` without owner approval. |
| `docker compose: unknown command` in WSL | Compose plugin not installed | Use `docker run` fallback (§4.1 Option B) or owner-approved plugin install; don't modify host Docker config automatically. |
| Port 5432/8080 already in use | Existing Postgres (e.g. legacy `agentatrium-db` on 5433) or another service | Check `ss -ltnp`; keep legacy container untouched; choose free `ATRIUM_DB_PORT`/`ATRIUM_BIND` and update `DATABASE_URL`/client URLs consistently; never kill unknown services. |
| `/health/ready` returns 503 | Postgres down/unreachable, wrong `DATABASE_URL`, pending/failed migration | Check `docker ps`/`docker logs atrium-postgres-wsl`; verify `server.env` user/password/db/port; inspect `journalctl -u atrium-server` (never log DB URL/password); restart server after fixing. |
| Server login works but cookies not sent over http | Secure cookies require HTTPS; dev loopback opt-out unset | For local loopback dev only set `ATRIUM_DEV_INSECURE_COOKIES=true` and restart, or use HTTPS reverse proxy; bearer PATs avoid cookies. Never expose insecure-cookie mode off loopback. |
| Worker exits: "token file is group/world readable" / permissions | Token file mode not 0600 or wrong owner/symlink | `sudo chown atrium-worker:atrium-worker /etc/atrium-worker/worker.token && sudo chmod 600 ...`; ensure regular file, not symlink; verify with `stat -c '%a %U:%G'`; restart unit. |
| Worker service fails to start: `EnvironmentFile` error / `200/CHDIR` | Wrong path/user/permission or missing dirs | `systemctl status`/`journalctl -u atrium-worker`; ensure `/etc/atrium-worker/worker.env` 0640 root:atrium-worker, `/var/lib/atrium-worker` exists owned by `atrium-worker`, `User=` exists; `systemd-analyze verify`. |
| Worker can't find `atrium-worker`/`opencode` after enabling `ProtectHome=yes` | Binary/config placed under `/home` | Install binaries in `/opt/atrium/bin`; configs in `/etc/atrium-worker`; roots in `/var/lib/atrium-worker`. |
| Worker not registering / claim loop empty / 401/403/426 | Server URL wrong (WSL->Windows loopback differs from same-distro loopback), token revoked/expired, project not in allowlist, loop paused/draining, protocol mismatch (426) | Keep server+worker in same WSL distro on `127.0.0.1:8080`; verify token allowlist/project, rotate if revoked; `POST /api/v1/projects/{id}/loop/resume`; check worker version/protocol v1 in journald (no token output). |
| Worker `stale_build` reported | Build differs from server policy | Check version and commit, follow §7, confirm registration and heartbeat. A `restarted` job alone cannot establish the running build. |
| OpenCode offline / version mismatch / provider auth missing | Owner-provided binary missing under `/opt/atrium/bin/opencode`, `ProtectHome` hidden config, wrong version, or auth dir unreadable | Check binary version and config dir perms (0700/0600 owned by worker user); P2-05 pins version; failure is infrastructure (no task attempt consumed). Real smoke requires owner-provided auth; never commit credentials. |
| Run fails with worktree/git errors | Git missing, repository URL unreachable/local base branch missing, dirty or conflicting worktree, root ownership | Verify `git` on worker toolchain path; check project `repository_url` has `dev` branch; dirty/conflicting worktrees are preserved intentionally — inspect under worktree root as owner; never force/reset/delete builder work automatically. |
| Worker/OpenCode container or bubblewrap errors | P4-02 sandbox not implemented in P2; Docker/bwrap optional/future | P2 uses `DirectProcessSandbox` (process containment only, not FS/network boundary). Do not expect bwrap/Docker isolation; renderer sandbox is P4-02. Do not mount Docker socket into worker. |
| WSL worker offline after closing terminal | WSL distro stopped/idle | Use holder/start-at-logon notes (§1.3); owner-approved startup only; check `systemctl is-active`. |
| `wsl --shutdown` broke legacy container | Shutdown stops all WSL processes/containers | Restart legacy container only with owner approval; plan `.wslconfig`/shutdown changes around it. |
| Smoke script exits 3 / BLOCKED | P2-06/P2-07 (or P2-02/03/05) runtime/endpoint not landed, token perms invalid, server not healthy, or systemd mode not approved | Read the printed blocked reason; verify prerequisites; do not fake evidence — record the blocker in `SMOKE_EVIDENCE.md`. |
| Tokens accidentally printed/leaked | Investigating; do not paste secret | Revoke immediately (`DELETE /api/v1/agent-tokens/{id}` or `/api/v1/tokens/{id}`), rotate, replace 0600 token file, inspect audit/events/logs for exposure; never commit secrets. |

---

## 10. Smoke and validation

- Offline checks: `bash deploy/wsl/lint-templates.sh` (bash syntax, unit directives, secret/path
  scans, optional compose config and `systemd-analyze` if available).
- Smoke helper: `bash deploy/wsl/smoke.sh --self-test`, `--dry-run`, then live
  (`SMOKE_RUNBOOK.md`). Live smoke is **blocked/pending** until P2-06/P2-07 land; record results
  in `SMOKE_EVIDENCE.md` without secrets.
