# Atrium P2 vertical-slice smoke runbook

Status: **checklist and script delivered; execution PENDING/BLOCKED** until the P2 vertical slice
runtime lands. Nothing in this file is evidence of a completed smoke run; record results in
`SMOKE_EVIDENCE.md` without secrets.

This checklist covers two lanes:

- **Lane A — CI fake-runtime vertical slice (deterministic; authoritative until real OpenCode is
  available):** real Postgres 17, real server/worker processes, real git worktree, deterministic
  fake agent runtime / fake OpenCode server. Owned by the P2-06/P2-07 tests and the P2 integration
  checkpoint (`cargo test --workspace --all-targets` with `DATABASE_URL`/`TEST_DATABASE_URL`).
- **Lane B — WSL live smoke with real OpenCode when available (owner-approved environment):**
  `deploy/wsl/smoke.sh` plus manual checks below. Requires owner-provided OpenCode binary/provider
  auth in WSL, systemd or foreground worker, and a running server/Postgres.

> **Current status (2026-12-16):** Lane B is **BLOCKED** because the P2 vertical-slice runtime is
> not integrated yet: P2-02 worker binary/config/transport is missing (worker main is still a P0
> stub), P2-06 executor/verify/review/merge and P2-07 minimal API/SSE/CLI/health wiring are not
> landed; P2-03/P2-05 modules are landing concurrently but do not yet wire the worker binary.
> Lane A is owned by those tasks/integration and was not executed by P2-08 template authoring.
> Do not fabricate evidence; re-run this checklist after the P2 runtime lands and append redacted
> results to `SMOKE_EVIDENCE.md`.

## Prerequisites and gates

- [ ] P2-02 worker runtime/config/token permission check landed; worker binary is no longer a P0
      stub and starts with the env keys in `deploy/wsl/worker.env.example` (or updated keys noted
      in `SMOKE_EVIDENCE.md`).
- [ ] P2-03 worktree service landed (one worktree per run, sync/dirty/conflict rules, merge to
      `dev` only, never `main`/force).
- [ ] P2-05 OpenCode adapter/fake runtime landed; real OpenCode binary/version and owner-provided
      provider auth exist for Lane B, or lane is explicitly marked fake/CI.
- [ ] P2-06 executor/verify/review/merge services landed.
- [ ] P2-07 HTTP API, SSE, health ready checks, minimal artifacts, CLI prototype landed (bootstrap
      owner entry documented; endpoints match `docs/api/openapi.json`).
- [ ] P2-07/P2-08 server config keys (artifact root/caps/recovery interval) documented and set in
      `/etc/atrium-server/server.env` (or noted as not applicable).
- [ ] Owner-approved environment only for Lane B: systemd/holder known, Docker/native Postgres 17
      reachable on loopback, no host/WSL config modified automatically, no legacy container/repo
      touched.
- [ ] `bash deploy/wsl/lint-templates.sh` and `bash deploy/wsl/smoke.sh --self-test` pass on WSL
      (token-permission tests must not be skipped on Linux).

## Lane A — CI fake-runtime vertical slice checklist

Run in CI (or locally against a clean Postgres 17 test DB). The CI workflow should remain green on
`dev`; note exact job/run URLs in evidence.

- [ ] `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
      `cargo test --workspace --all-targets` pass with Postgres 17 (`atrium_test`).
- [ ] Clean-DB migrations apply (baseline + `0002_runtime.sql` + `0003_artifacts.sql` when P2-07
      lands); upgrade-from-P1 test passes; events append-only trigger rejects update/delete.
- [ ] P2-06 integration test with fake runtime + real git worktree proves: project/PAT -> task
      create/queue -> worker register/claim -> worktree -> fake agent edit/commit -> verify pass ->
      reviewer approve -> policy -> `merge_run` -> `dev` advanced with merge commit, `main`
      untouched, task Done/run succeeded; evidence/events persisted.
- [ ] Verify failure/feedback signature gate cases pass (new signature -> Ready; repeated same
      signature/exhausted attempts -> Blocked; infrastructure failures do not consume attempts).
- [ ] HumanApproval + DesignStudy/VisualTask never automerge; human review endpoint authorization
      matrix passes; dirty/conflict worktree cases preserve builder work.
- [ ] Worker restart/lease recovery test passes: expired lease -> infrastructure failure, no task
      attempt consumed, new worker claims/requeues, stale result/events rejected `409 lease_lost`,
      duplicate completion idempotent, no duplicate merge/events.
- [ ] SSE tests: authenticated `/api/v1/events` (or project/run stream per P2-07 contract), ordered
      frames, reconnect with `Last-Event-ID` no gaps/duplicates, agent token denied, redaction.
- [ ] Security gates pass: agent token restricted to `/api/v1/worker/*`; project isolation;
      no secrets in prompts/events/logs/artifacts/errors; merge guard refuses `main`/force;
      sandbox/exec containment tests on Linux CI.
- [ ] Record in `SMOKE_EVIDENCE.md`: commit SHA, CI run id/date, test commands/results, whether
      runtime was fake, and any excluded test/blocker. Never paste secrets or raw env.

## Lane B — WSL live smoke checklist (real OpenCode when available)

Use a clean/dedicated local project or let `smoke.sh` create a uniquely named smoke project with a
temporary local `dev` test repository. Read `RUNBOOK.md` §1–§5 first. Current `smoke.sh` modes:

```bash
bash deploy/wsl/smoke.sh --self-test   # token permission + test-repo fixture checks, no server
bash deploy/wsl/smoke.sh --dry-run     # preflight + prints runtime readiness; no server mutations
# Live (session flow: owner login -> project -> scoped PAT -> agent token -> task -> worker -> ...):
ATRIUM_SMOKE_SESSION_FLOW=1 \
ATRIUM_OWNER_EMAIL='owner@example.invalid' \
ATRIUM_OWNER_PASSWORD_FILE="$HOME/.config/atrium/owner.pw" \
ATRIUM_SMOKE_REVIEW_POLICY=full_autonomy \
bash deploy/wsl/smoke.sh
# Alternative Mode B (reuse an existing project, PAT with token:manage + project scopes):
ATRIUM_PROJECT_ID='<project uuid>' ATRIUM_PAT_FILE="$HOME/.config/atrium/smoke.pat" \
  bash deploy/wsl/smoke.sh
```

`ATRIUM_SMOKE_RUNTIME=fake` is only usable if the integrated P2-05/P2-06 worker binary exposes
a fake runtime selector; otherwise CI tests are the fake-runtime lane (Lane A) and any fake
result must be labeled fake, never "real OpenCode".

If `smoke.sh` exits `3` (**BLOCKED**) because endpoints/worker/runtime are missing, or because
systemd mode lacks `ATRIUM_SMOKE_ALLOW_SYSTEMCTL=1`, record the exact blocker and stop. Do not
rewrite results manually as success.

Systemd mode (owner-approved): set `ATRIUM_SMOKE_WORKER_MODE=systemd`,
`ATRIUM_SMOKE_ALLOW_SYSTEMCTL=1`, `ATRIUM_PROJECT_ID`, `ATRIUM_PAT_FILE`, and ensure the owner
already started an `atrium-worker.service` whose `/etc/atrium-worker/worker.token` allowlist
includes that project; the script only observes the active unit (never edits/starts/stops it) and
checks the token file mode. It does not create/rotate worker tokens in that mode.

Smoke secret files are created by the owner outside the repository with mode 0600/0400 and
never echoed to history/logs/evidence:

```bash
install -d -m 0700 "$HOME/.config/atrium"
# PAT (created once via session API/CLI; paste/read without echo):
install -m 0600 /dev/null "$HOME/.config/atrium/smoke.pat"
# Owner password for the session flow (only if using ATRIUM_SMOKE_SESSION_FLOW=1):
install -m 0600 /dev/null "$HOME/.config/atrium/owner.pw"
# read -rsp / paste into the files without printing; verify only metadata:
stat -c '%a %U:%G %n' "$HOME/.config/atrium/smoke.pat" "$HOME/.config/atrium/owner.pw"
```

### B1. Environment and secrets preflight

- [ ] WSL Ubuntu 24.04, systemd active (`systemctl is-system-running`), native checkout, no `/mnt`
      roots; `.wslconfig` changes (if any) owner-approved; no agent edits to host/WSL config.
- [ ] Binaries built from recorded commit and installed under `/opt/atrium/bin` (or explicit
      `ATRIUM_WORKER_BIN`/`ATRIUM_CLI_BIN` for foreground dev); record versions and build commits.
- [ ] `server.env` mode 0600; `worker.env` non-secret mode 0640; `worker.token` mode 0600 regular
      file owned by worker service user; PAT/owner password files mode 0600 outside repo; worker
      rejects group/world-readable token files (verify rejection with a temp 0644 file).
- [ ] Postgres 17 healthy on loopback (`docker ps`/`pg_isready`); legacy `agentatrium-db` untouched.
- [ ] Server reachable on loopback; `GET /health/live` 200 `{"status":"ok"}` and `GET
      /health/ready` 200 `{"status":"ready"}` (503 means DB/migrations broken → fix before smoke).
- [ ] Owner bootstrap completed once via P1-03/P2-07 entry; no owner password stored in repo/env.

### B2. Project, tokens and task (API/CLI with PAT)

- [ ] Create project (`POST /api/v1/projects` via owner session + CSRF, or P2-07 CLI) with
      `default_branch: dev`, `verify_command` pointing at a deterministic verify script in the test
      repo (e.g. `bash scripts/verify.sh`), `repository_url` pointing at the local test git repo
      (`file:///.../atrium-smoke-origin.git`), and `review_policy: full_autonomy` for the automerge
      path (also exercise `human_approval` separately for the human decision gate).
- [ ] Create scoped PAT (`POST /api/v1/tokens`) with project allowlist + scopes (`project:read`,
      `project:write`, `task:read`, `task:write`, `task:queue`, `task:review`, `run:read`,
      `run:write`, `run:cancel`, `events:read`, `artifact:read`, `artifact:write`, and
      `token:manage` if the smoke script creates the agent token via PAT); token written once to a
      0600 file; never printed/logged/placed in URL. Read-only PAT mutation check optionally
      verified (403 insufficient_scope / read-only denial).
- [ ] Create agent token (`POST /api/v1/agent-tokens`) with only `worker:*` scopes and project
      allowlist containing the test project; `atr_agt_...` written once to worker token file mode
      0600. Verify agent token is rejected outside `/api/v1/worker/*` (e.g. `GET
      /api/v1/projects` → 403 `insufficient_scope`, audit event) and PAT/session are rejected on
      `/api/v1/worker/*`.
- [ ] Create task (`POST /api/v1/projects/{project_id}/tasks`) with title/description/acceptance
      criteria instructing the agent to add/modify a file (e.g. `smoke.txt`); verify initial
      status `backlog`.
- [ ] Queue task (`POST /api/v1/tasks/{task_id}/queue`) → task `ready`; `run_task` command
      enqueued idempotently; verify loop pause/resume/drain gating if exercised.

### B3. Worker registration, claim and worktree

- [ ] Worker started foreground or via approved systemd unit (`ATRIUM_SMOKE_ALLOW_SYSTEMCTL=1` only
      for owner-approved unit) with token file + non-secret env/config; logs redacted (grep token
      file value against worker log/journal → must not match; never print token).
- [ ] Worker registers (`worker.registered` event/worker record with `worker_id`, protocol 1,
      capabilities/toolchains/OpenCode version, capacity) and heartbeats; project allowlist enforced
      (a different project's command is not claimed).
- [ ] Worker claims `run_task` with lease; event stream includes `run.*` progress; lease renews
      while running; capacity respected.
- [ ] Worktree created under `ATRIUM_WORKER_WORKTREE_ROOT` for this run/task on a task branch from
      `dev`; one worktree per run; server checkout/root untouched; no host git config writes
      (isolated git env); base commit recorded on run. (If worktree is cleaned on completion,
      capture evidence during the run or from worker events/run detail.)
- [ ] OpenCode invoked via P2-05 adapter with server-rendered prompt (no secret material in
      prompt); run-scoped config/data dirs under worker tmp root; provider auth not in env file/logs.
      For Lane A fake runtime label explicitly fake; for Lane B record real OpenCode version.

### B4. Run, verify, review policy and merge to dev

- [ ] Agent commits/changes on task branch; dirty-tree check clean after worker commit; diff/commit
      summary recorded bounded/redacted; verify command runs in worktree with allowlisted env
      (`DOTNET_ADD_GLOBAL_TOOLS_TO_PATH=false`, no `ATRIUM_*`/`DATABASE_URL`/provider secrets) and
      exits 0; verify output bounded/redacted and persisted (`verify_exit_code`, summary/events).
- [ ] Reviewer agent session ran read-only; tree/head unchanged; strict verdict parsed; reviewer
      evidence stored (approve case). Malformed/mutated reviewer output/offline classified
      configuration/infrastructure without consuming task attempt (optional negative case if
      feasible).
- [ ] Policy: `full_autonomy` implementation task with verify pass + reviewer approve enqueues
      `merge_run` only after server policy; `human_approval` waits at `review`/
      `waiting_for_approval` and merges only after `POST /api/v1/runs/{run_id}/review` with
      `{"decision":"approve"}` by an authorized member/manager/owner (viewer/tester/agent denied);
      DesignStudy/VisualTask never automerge (covered by CI/tests).
- [ ] Merge to `dev`: `merge_run` creates merge commit on `dev` (no force, no `main`/`master`
      touched; test repo `dev` contains task changes + merge commit; local origin not force-pushed).
      Run detail shows status `succeeded` (or contract equivalent) with `merge_commit`, `head_commit`,
      `verify_exit_code=0`, usage/session stats; task status `done`. If worker repo path is
      accessible, verify `git -C <worker repo> rev-parse refs/heads/dev` includes merge commit and
      `refs/heads/main` does not exist.
- [ ] Failure/negative checks (if feasible): verify failure returns task to `ready` with new
      feedback signature (attempts consumed); repeated same signature/exhausted attempts blocks;
      infrastructure failure (e.g. stop worker/OpenCode offline) does not consume task attempts.

### B5. SSE, events, evidence and redaction

- [ ] `GET /api/v1/events` (or P2-07 documented stream route; e.g. `?project_id=<id>`/run filter)
      authenticated with PAT `events:read` streams SSE frames `id:`, `event:`, `data:` with
      increasing `seq`; persisted events exist for project/task/run (`run.created`,
      `run.status_changed`/evidence events, `review.decision`, `task.*`, worker events).
- [ ] Reconnect with `Last-Event-ID: <last seq>` replays missed events with no duplicates/gaps;
      agent token denied on SSE; project isolation holds.
- [ ] Run detail (`GET /api/v1/runs/{run_id}`) and run events (`GET /api/v1/runs/{run_id}/events`)
      show bounded/redacted evidence: prompt/agent events summary, commits/diff summary, verify
      output, reviewer verdict/feedback, tokens/cost stats (absent values reported honestly), merge
      evidence; minimal artifacts upload/download basics (`POST /api/v1/runs/{run_id}/artifacts`,
      `GET /api/v1/artifacts/{id}`) work if exercised.
- [ ] Secret redaction check: neither PAT nor agent token/PAT file contents appear in run detail,
      events, SSE frames, worker log, server log/journal or evidence output (grep token files as
      patterns, never print values). No raw host secrets/DB URL in logs.

### B6. Worker restart/lease recovery check (optional `--restart-check` / when feasible)

- [ ] With `ATRIUM_SMOKE_RESTART_CHECK=1`, queue a second task and wait for an active run/lease;
      gracefully stop worker (foreground SIGTERM / approved `systemctl stop`); confirm graceful
      shutdown stops claiming/cancels active work without submitting stale result.
- [ ] Let server lease expiry/recovery run (configure recovery interval/lease TTL per P2-07/P2-02
      config; wait up to configured timeout): run marked infrastructure failure, task returns
      `ready`/requeued, `attempts_used` not consumed, `infrastructure_attempts` incremented; stale
      events/results from old lease rejected `409 lease_lost`; restart worker and confirm task
      completes/merges without duplicate merges/events.
- [ ] If lease TTL/recovery interval makes this infeasible in the smoke window, mark the item
      **not executed (CI coverage reference)** rather than claiming it ran.

### B7. Cleanup and evidence recording

- [ ] Worker stopped gracefully; temp worker process exited; foreground temp test repo/work
      directory removed (token files deleted even with `--keep-temp`); test agent token revoked
      (`DELETE /api/v1/agent-tokens/{id}`), smoke PAT revoked (`DELETE /api/v1/tokens/{id}`) if
      created by the script; nothing removed outside the temp/worker roots; no `/mnt` or host paths
      touched.
- [ ] Fill in `SMOKE_EVIDENCE.md` with date (UTC), commit SHA, distinct binary versions/build
      commits, WSL kernel/distro, OpenCode version (or "fake runtime — CI only"), Postgres version,
      review policy, stages pass/fail/blocked, redacted IDs/commit SHAs, commands run, and any
      blocked item with exact owner action needed. Never include tokens, cookies, passwords,
      Authorization headers, full env dumps or provider credentials.

## Expected result summary

| Lane | Runtime | Status |
|---|---|---|
| Lane A CI fake-runtime vertical slice | deterministic fake runtime / fake OpenCode server | Pending P2-06/P2-07 integration; run in CI and record |
| Lane B WSL live smoke | real OpenCode on WSL (owner-provided) | **BLOCKED — pending P2-02/03/05/06/07 + owner OpenCode auth** |

Record exact status in `SMOKE_EVIDENCE.md`; when blocked, the blocker is the result.
