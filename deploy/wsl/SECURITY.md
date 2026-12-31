# Atrium deployment security notes (WSL/Linux worker, P2-08)

These notes supplement `docs/SECURITY.md` for the Linux/WSL deployment templates in this directory.
They are binding for operators and agents using `deploy/wsl/**`.

## Service accounts and credentials

- The worker runs as a **dedicated non-root service account** (example `atrium-worker`, nologin
  shell) under systemd, or as the owner's own user in foreground smoke runs. Never run the worker
  as root, never grant sudo, never add it to the `docker` group in P2.
- The worker holds **only its scoped agent token** (`atr_agt_...`, restricted to `/api/v1/worker/*`
  and an explicit project allowlist in its scopes) plus task input from the server. It never
  receives `DATABASE_URL`, server secrets, PATs, owner passwords, OpenCode provider credentials in
  its env file, or host SSH keys.
- Worker token file: mode **0600**, owned by the worker service user, regular file (not a
  symlink), never committed, never passed on the command line, never printed/logged. The worker
  config loader rejects group/world-readable token files (P2-02); `smoke.sh` applies the same
  check before launching a worker. Rotate via `POST /api/v1/agent-tokens/{id}/rotate` and replace
  the file atomically (new file mode 0600 + rename), then restart the worker; revoke via
  `DELETE /api/v1/agent-tokens/{id}`.
- Server env file `/etc/atrium-server/server.env` contains the Postgres URL/password: mode 0600
  owned by the server service user. `worker.env` is non-secret (0640 root:atrium-worker).
  Compose env files with DB passwords are owner-created outside the repo (e.g.
  `$HOME/.config/atrium/compose.env`, mode 0600) and passed with `--env-file`; never commit them
  (a repo-local `.env` is gitignored as a fallback only). Backup files are secret material.
- Never enable HTTP body/trace logging on auth/token/worker routes; worker and server structured
  logging redact known secrets and token patterns. Do not paste token files, env files, JWTs,
  cookies or provider auth into issues, docs, screenshots or evidence files.

## Host split and trust boundaries

- **Server** is the sole durable authority (Postgres, queue/leases, auth, audit, artifacts,
  realtime events). It binds `127.0.0.1:8080` by default; Postgres binds loopback only. Do not add
  host firewall exceptions, port proxies or public binds automatically. Remote access belongs
  behind an owner-managed TLS reverse proxy later.
- **Worker** is a disposable executor. It talks only to the server HTTP API with its agent token
  and owns only its configured roots (`/var/lib/atrium-worker/{data,repos,worktrees,tmp,
  toolchains}`). It never connects to Postgres, other workers or clients.
- For a [managed upgrade](P3-09-UPDATES.md), the worker fetches artifacts directly
  from the approved HTTPS directory without the agent token. Keep the signing key
  offline and isolate the private update root from task processes. The identity
  probe executes approved code as the service user; an empty environment and
  mode 0700 cannot protect the state against another process with the same UID.
- **Server and worker never share a working tree, checkout, worktree root or service user.** The
  server stores artifacts under its own state root (`/var/lib/atrium-server/artifacts` once P2-07
  lands); the worker stages repos/worktrees/tmp under its own roots. One git worktree per task
  run; dirty/conflicting worktrees stay untouched for the builder.
- **OpenCode/toolchains/project code are untrusted execution.** P2-04 process containment
  (minimal env allowlist, cwd containment, process-group kill on timeout/cancel/lease loss,
  bounded output, no host HOME/SSH/Docker socket) is **not** a filesystem or network security
  boundary. Full toolchain/renderer sandboxing (bubblewrap/Docker, read-only source snapshot,
  network off by default, cgroup/rlimits) is P4-02. For P2 dogfooding, rely on the dedicated
  non-root service user, loopback-only services, systemd hardening and owner-approved projects.

## Systemd hardening and tradeoffs

- Enabled: `NoNewPrivileges=yes`, `PrivateTmp=yes`, `ProtectSystem=strict`, `ProtectHome=yes`,
  `ReadWritePaths` limited to the service state root, `StateDirectory`, `UMask=0077`,
  `ProtectKernelTunables/Modules/ControlGroups`, `RestrictSUIDSGID`, `LockPersonality`,
  `RestrictRealtime`, `MemoryMax`/`MemoryHigh`/`CPUQuota`/`TasksMax`/`LimitNOFILE`.
- Disabled deliberately:
  - `MemoryDenyWriteExecute` — OpenCode/Node/.NET/V8 JIT toolchains need writable+executable
    mappings; enabling it would break runs.
  - `RestrictNamespaces` — future unprivileged bubblewrap (P4-02) requires user namespaces.
  - `SystemCallFilter`/`ProtectProc=invisible` tuning — not needed for P2 and can break toolchains;
    process containment remains the P2 control.
- `ProtectHome=yes` hides `/home` and `/root`: install binaries under `/opt/atrium/bin`, OpenCode
  config/auth under `/etc/atrium-worker/opencode` (0700/0600, owned by worker user) and worker
  roots under `/var/lib/atrium-worker`. Do not put runtime files under a user home directory.
- No Docker socket, no Windows automount (`/mnt/*`), no interop (`*.exe`/PowerShell) is exposed to
  the worker unit.

## Host safety (Windows/WSL)

- Agents do not write the Windows registry, host/user `PATH`, shell profiles, Event Log, Windows
  Task Scheduler, mapped drives, `/etc/wsl.conf`, `.wslconfig`, systemd units, firewall rules,
  Docker daemon config or legacy containers. All such steps in `RUNBOOK.md` are owner actions.
- Keep the existing WSL isolation posture (`automount.enabled=false`,
  `interop.enabled=false`, `appendWindowsPath=false`) unless the owner explicitly approves a
  change. Consequently, checkouts, toolchains, OpenCode and config must live on the native Linux
  filesystem, never on `/mnt/*`.
- `.wslconfig` recommendations are advisory and owner-applied. Applying them requires
  `wsl --shutdown`, which also stops other WSL processes/containers (including legacy
  `agentatrium-db`); never run that automatically or without owner approval.
- Legacy containers/repos (`agentatrium-db` on port 5433, old AgentAtrium/Redline checkouts) stay
  untouched. Use the new loopback Postgres container/volume and ports documented in the runbook.
- Windows is desktop/extension/dev only; there is no Windows worker, service wrapper, scheduled
  task or NSSM template.

## No host secrets committed

- Committed files under `deploy/wsl/**` contain only placeholders (`CHANGE_ME...`,
  `REPLACE_WITH...`) and file paths. `.env`, `.env.*`, `*.token`, `*.log`, keys and certificates
  are gitignored and must never be created inside the repository by the runbook steps (use
  `/etc/atrium-*`, `/var/lib/atrium-*`, and owner-restricted temp dirs).
- `SMOKE_EVIDENCE.md` must contain only non-secret identifiers/versions/statuses (project/task/run
  ids, commit SHAs, tool versions, redacted summaries). Never paste tokens, cookies, env dumps,
  Authorization headers or provider credentials.
- Incident/rotation: if an agent token or PAT is suspected leaked, revoke it immediately
  (`DELETE /api/v1/agent-tokens/{id}` / `DELETE /api/v1/tokens/{id}`), rotate, check audit/events,
  and replace the token file with mode 0600 before restarting the worker.

## Out of scope

- No elevated/administrative worker mode, no backdoor, debug shell, privileged helper, secret
  bypass, or Windows worker is provided or referenced by these templates. Workers use only the
  scoped agent-token API; all authority (queue, leases, policy, merge, audit) stays on the server.
- No automatic host/WSL configuration changes, firewall changes, port forwarding, or service
  installation are performed by templates or scripts.
