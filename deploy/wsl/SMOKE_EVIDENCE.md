# Atrium P2 smoke evidence

This file records redacted smoke evidence for P2-08. **No secrets, tokens, cookies, passwords,
Authorization headers, env dumps or provider credentials may ever be written here.**

Rule: never fabricate state. If a prerequisite/environment is unavailable, record the blocker and
the exact owner action needed. A live WSL smoke with real OpenCode is not equivalent to the CI
fake-runtime vertical slice; label the runtime honestly.

## Current status — 2026-12-16 (Template delivery entry)

| Field | Value |
|---|---|
| Task | P2-08 Local WSL worker bring-up (deployment templates, runbook, smoke checklist/script) |
| Environment used for authoring | Windows workstation checkout; template-only changes under `deploy/wsl/**` |
| Live WSL smoke with real OpenCode | **BLOCKED / NOT RUN — pending P2 runtime and owner-approved WSL/OpenCode environment** |
| CI fake-runtime vertical slice (Lane A) | **NOT RUN by P2-08** — pending P2-06/P2-07 integration checkpoint (CI workflow owned by those tasks) |
| Claimed smoke evidence | **None** (no live or CI vertical-slice result is claimed here) |

### Blockers / pending prerequisites

1. **P2-06 run executor/verify/review gate and P2-07 minimal API/SSE/CLI/health wiring are not
   landed** in the working tree at authoring time; the P2 vertical slice cannot execute yet.
2. **P2-02 worker runtime/config/transport is not landed**; `atrium-worker` and `atrium-cli`
   binaries are still P0 stubs (`println!("atrium-... 0.1.0")`). P2-03/P2-05 modules began
   appearing in the working tree concurrently during authoring but do not yet wire the worker
   binary; live smoke remains blocked until the worker starts, registers and executes a run.
3. **Real OpenCode/provider credentials and owner-approved WSL environment** are owner-provided
   and were not modified or exercised. No host `/etc/wsl.conf`, `.wslconfig`, systemd units,
   containers, legacy repos or scheduled tasks were changed by P2-08 authoring.
4. **Worker config env key names** in `worker.env.example`/`smoke.sh` follow the deployment
   contract documented in `RUNBOOK.md`; P2-02 owns the final loader/key names. Re-check and align
   before the live smoke run.
5. `systemd-analyze verify` and `docker compose config` validation require the WSL environment
   (see below for which local offline checks ran).

### Offline validation actually performed for this delivery

Only template/script self-checks were run on the authoring host (no Atrium server, no worker
runtime, no live smoke):

| Check | Command | Result |
|---|---|---|
| Shell syntax | `bash -n deploy/wsl/smoke.sh && bash -n deploy/wsl/lint-templates.sh` | **PASS** |
| Template lint / directives / no-secret / host-path scan | `bash deploy/wsl/lint-templates.sh` | **PASS** (all unit directive, env placeholder, loopback compose, no-Windows-worker, no-secret and no-host-path checks passed; `docker compose config` validated `compose.yaml` using the authoring host's compose plugin; `systemd-analyze verify` skipped on Windows host — run in WSL after owner review) |
| Smoke self-test (token perms + test repo fixture) | `bash deploy/wsl/smoke.sh --self-test` | **PASS** for temp test-repo fixture (dev branch, deterministic `scripts/verify.sh`, no `main`, cleanup); POSIX token-mode assertions were **skipped on the Windows authoring filesystem** (chmod 0600/0644 not preserved: both stat as 0600) — must pass on Linux/WSL (`0600` accepted; `0644`/`0640`/symlink rejected). Re-check on WSL before live smoke. |
| Smoke dry-run preflight | `bash deploy/wsl/smoke.sh --dry-run` | **PASS** offline preflight (no server state mutated; server not reachable; curl/python3 present; runtime reported pending: worker/cli still P0 stubs; `/opt/atrium/bin/opencode` not found on Windows authoring host) |
| Live smoke gate check | `bash deploy/wsl/smoke.sh` | **BLOCKED (exit 3)** as expected: "worker runtime not landed: crates/atrium-worker/src/main.rs is still the P0 stub" — no live smoke executed |
| Docker Compose template validation | `docker compose -f deploy/wsl/compose.yaml --env-file deploy/wsl/compose.env.example config -q` (via lint script, authoring host compose plugin) | **PASS** (config only; no containers started, no Docker daemon/volume changes) |
| `systemd-analyze verify` | `systemd-analyze` not available on Windows authoring host | Not run; run in WSL (`ATRIUM_LINT_SYSTEMD_VERIFY=1 bash deploy/wsl/lint-templates.sh` / `systemd-analyze verify` after owner install, `RUNBOOK.md` §5.3) |
| Implicit `.gitignore` check | `git check-ignore -v` on all `deploy/wsl/**` files | None ignored (safe to commit; no `.env`/token/key/log files exist) |

### Required future entries (fill after P2 runtime lands)

Add one entry per run using the structure below.

```markdown
## YYYY-MM-DD — <Lane A CI fake runtime | Lane B WSL real OpenCode | blocked attempt>

- **Status:** PASS | FAIL | BLOCKED
- **Runtime:** fake runtime (CI) | real OpenCode (version: ...)
- **Commit / build:** repo commit `<sha>`; server version `<version>` build `<commit>`;
  worker version `<version>` build `<commit>`; CLI version `<version>`
- **Environment:** Ubuntu 24.04 WSL2 kernel `<uname -r>`; Postgres 17 (`postgres:17-alpine`);
  systemd or foreground; compose or docker-run
- **Owner approval / host changes:** none by agents; list any owner-applied steps (no secrets)
- **Commands:** exact commands run (e.g. `bash deploy/wsl/smoke.sh ...`, CI job/run URL)
- **Stages:**
  - [ ] health live/ready
  - [ ] owner bootstrap/login, project, scoped PAT, agent token
  - [ ] task create/queue
  - [ ] worker register/heartbeat/claim
  - [ ] worktree created (branch/base)
  - [ ] agent run + commit + verify
  - [ ] reviewer verdict + policy
  - [ ] merge to dev (merge commit `<sha>`); main untouched
  - [ ] SSE/events/evidence persisted; redaction check
  - [ ] restart/lease recovery (or "not executed, covered by CI `<test>`")
- **Redacted IDs/evidence:** project `<uuid>`, task `<uuid>`, run `<uuid>`, worker `<uuid>`,
  merge commit `<sha>`, event counts; no tokens/secrets.
- **Blockers / follow-ups:** exact missing prerequisite or owner action.
```

Owner steps needed before Lane B can be attempted (details in `RUNBOOK.md`):
- P2-02..P2-07 runtime integrated and binaries built; P2-07 API/SSE/CLI bootstrap entry documented.
- Owner-approved WSL Ubuntu 24.04 with systemd, native checkout, loopback Postgres 17, server
  running with `/health/ready` 200.
- Owner-provided OpenCode binary/version and provider auth in `/etc/atrium-worker/opencode`
  (never committed); owner-created service users/dirs/token file 0600; owner-approved systemd
  installation or foreground smoke.
- Clean local test repo or smoke-script temporary fixture; owner-created PAT/owner password files
  mode 0600 outside the repo.
