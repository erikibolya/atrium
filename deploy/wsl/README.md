# Atrium — Linux/WSL worker deployment (P2-08)

This directory contains the committed, owner-installable deployment templates, runbooks and smoke
tooling for running the Atrium server and headless worker on Linux/WSL2. Nothing here is installed
or applied automatically: every host change (system users, `/etc`, systemd units, Docker
containers, `.wslconfig`, `/etc/wsl.conf`, firewall, scheduled tasks) is an explicit owner action
documented in `RUNBOOK.md`.

Windows is **not** a worker host. The Windows side runs the desktop client, browser extension and
developer tools only. There are no Windows service/NSSM/Task Scheduler worker templates.

## Status

- **P3-09:** the default unit starts the fixed binary. Linux `--launch-managed`
  requires explicit approval for one release. Local registration and loopback TLS
  tests passed; systemd, WSL and live publisher HTTPS remain unverified.

### P2-08 template delivery (2026-12-16, historical)

- Templates, runbook, smoke checklist/script and evidence template: **delivered**.
- Live WSL smoke with real OpenCode: **BLOCKED / PENDING** until the P2 vertical slice runtime
  lands (P2-02 worker binary/config/transport, P2-06 executor/verify/review/merge, P2-07
  API/SSE/CLI; P2-03/P2-05 modules are landing concurrently but do not yet wire the worker
  binary). At authoring time the worker binary and CLI were still P0 stubs and the P2-06/P2-07
  runtime was not integrated. No live smoke evidence is claimed; see `SMOKE_EVIDENCE.md` and
  `SMOKE_RUNBOOK.md`.
- CI fake-runtime vertical slice is owned by the P2 integration checkpoint (P2-06/P2-07 tests).
  This directory documents the checklist and does not fabricate CI or live results.

## Files

| File | Purpose |
|---|---|
| `atrium-worker.service` | systemd unit template for the headless Linux/WSL worker (`Restart=always`, resource limits, hardening, journald logging). |
| `atrium-server.service` | Optional local/WSL systemd unit template for the control-plane server (template, not auto-installed). |
| `worker.env.example` | Non-secret worker environment template (`/etc/atrium-worker/worker.env`). Token lives in a separate 0600 file. |
| `server.env.example` | Server environment template with placeholder DB URL (`/etc/atrium-server/server.env`, mode 0600). |
| `compose.yaml` | Docker Compose template for local Postgres 17 (loopback-only) plus optional `container-dev` server profile. |
| `Dockerfile.server` | Optional dev-only server image used by the compose `container-dev` profile. |
| `compose.env.example` | Placeholder env values for `compose.yaml` (never real secrets). |
| `RUNBOOK.md` | Full WSL2 setup/operate/backup/upgrade/troubleshooting runbook. |
| `SMOKE_RUNBOOK.md` | P2 vertical-slice smoke checklist (CI fake runtime + WSL real OpenCode when available). |
| `P3-09-UPDATES.md` | Signed release approval, launcher preflight, handoff and recovery. |
| `SMOKE_EVIDENCE.md` | Isolated Linux OpenCode and update checks, loopback HTTPS, live deployment gaps and historical P2 checks. |
| `SECURITY.md` | Deployment security notes, trust boundaries, host-safety and out-of-scope rules. |
| `smoke.sh` | Idempotent bash smoke helper: `--self-test`, `--dry-run`, live stages (blocked cleanly when runtime/API is absent). Never prints tokens. |
| `lint-templates.sh` | Offline template checks: bash syntax, unit directives, compose/secret/path scans, optional `docker compose config`/`systemd-analyze`. |

## Quick start (owner actions, after P2 runtime lands)

```bash
# 1. Read the runbook and security notes first.
less deploy/wsl/RUNBOOK.md deploy/wsl/SECURITY.md

# 2. From a native Linux/WSL checkout (not /mnt/*), validate templates offline:
bash deploy/wsl/lint-templates.sh
bash deploy/wsl/smoke.sh --self-test
bash deploy/wsl/smoke.sh --dry-run

# 3. Owner installs config/users/units per RUNBOOK.md (never run by agents).
# 4. Live smoke (requires running server, PAT/project, owner-provided OpenCode or explicitly
#    labeled fake runtime in CI; see SMOKE_RUNBOOK.md):
bash deploy/wsl/smoke.sh
```

## Key decisions

- **Restart policy:** worker uses `Restart=always` with `RestartSec=5` and `StartLimit*` bounds.
  Exit 75 hands off an approved installation. `RestartPreventExitStatus=3` leaves a permanent
  configuration, authorization, protocol or update receipt error for operator action.
  `systemctl stop` stops it normally.
- **Systemd hardening tradeoffs:** `NoNewPrivileges=yes`, `ProtectSystem=strict`, `ProtectHome=yes`,
  `PrivateTmp=yes`, `ReadWritePaths=/var/lib/atrium-worker` (worker) and `/var/lib/atrium-server`
  (server). `MemoryDenyWriteExecute` is intentionally omitted (OpenCode/Node/.NET JIT need
  executable memory) and `RestrictNamespaces` is intentionally omitted so future unprivileged
  bubblewrap (P4-02) can work. `ProtectHome=yes` means binaries live under `/opt/atrium/bin`, not
  in `/home`.
- **No OpenCode service unit:** OpenCode is spawned per run by the worker adapter with isolated
  run-scoped config/data dirs; a long-lived system OpenCode daemon would contradict ADR-009 and
  the P2-05 adapter boundary.
- **No containerised worker in P2 compose:** the worker runs natively under systemd or foreground
  for smoke/dev. Renderer/worker container sandboxing is P4-02. `compose.yaml` supplies loopback
  Postgres 17 and an optional dev server profile only.
- **Worker config key names are a deployment contract pending P2-02:** P2-02 owns the worker
  config loader. `worker.env.example` and `smoke.sh` use the keys listed there; keep them in sync
  with P2-02's implementation when it lands (documented in `RUNBOOK.md` and `SMOKE_RUNBOOK.md`).
- **No secrets in templates or env examples:** only `CHANGE_ME`/placeholder values and file
  references. Real env/token files are owner-created outside git with restrictive permissions.
- **No host mutation:** no scripts edit `.wslconfig`, `/etc/wsl.conf`, systemd units, PATH,
  registry, scheduled tasks, firewall or old containers. `smoke.sh` only uses a temporary test
  repository/work directory it creates itself and removes it on exit.
