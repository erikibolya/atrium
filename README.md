# Atrium

Atrium is a self-hosted operations platform for autonomous AI agents: projects, tasks, runs,
verification, review, budgets, knowledge, visual collaboration and operational control. It is
the successor to AgentAtrium and Redline, rebuilt from day one as a Rust workspace with Tauri v2
desktop clients, a browser capture extension and a server-hosted Ops dashboard.

The name **Atrium** is the umbrella brand:

- **Atrium** — control plane, API, server and workers (`atrium-server`, `atrium-worker`).
- **Atrium Design** — human-only visual design review: briefs, render variants, previews and
  decisions (never automerges).
- **Atrium Capture** — MV3 browser extension and desktop capture for annotated screenshots,
  video/trace evidence, offline drafts and visual proof.
- **Atrium Brief** — authoring workspace for briefs, flowcharts, machine/dependency graphs,
  bounded sketches, conversion to tasks/goals, knowledge/capture links and human review.
- **Atrium Ops** — technical admin dashboard served at `/ops`: workers, queues, runs, logs,
  metrics, alerts, storage, token/session administration and audited operations actions.

## Status

[Desktop 0.1.9 on Linux](docs/release/0.1.9.md) supports screen and window recording.
Windows remains on 0.1.6. The [Windows recording backend](docs/runbooks/windows-capture.md)
is disabled by default pending native verification. The [Capture extension](apps/extension/README.md)
is available for private tests. Review its permissions before installation.

The current development tree adds [optional media previews](docs/runbooks/visual-decoder.md),
team filters, submission recovery, visual comparisons in Hub and Studio, Brief review,
[signed worker updates](deploy/wsl/P3-09-UPDATES.md) and
[history migration tools](scripts/legacy-import/README.md).
See [local checks](docs/TESTING.md) and [remaining acceptance steps](docs/tasks/BLOCKERS.md)
for the distinction between local results, deployment and release approval.

## Start here

- [docs/PROGRESS.md](docs/PROGRESS.md) — development checkpoints and verification.
- [docs/PLAN.md](docs/PLAN.md) — phased long-term plan and task checklist.
- [docs/SPEC.md](docs/SPEC.md) — product specification and behaviour.
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — components, crates, data flow, security boundaries.
- [docs/CONTRACTS.md](docs/CONTRACTS.md) — API/event/worker/renderer/capture/MCP contracts.
- [docs/SECURITY.md](docs/SECURITY.md) — threat model, secret handling, sandbox/upload/desktop rules.
- [docs/DESIGN_SYSTEM.md](docs/DESIGN_SYSTEM.md) — design language, tokens and themes.
- [docs/TESTING.md](docs/TESTING.md) — testing policy and current suite inventory.
- [docs/tasks/](docs/tasks/) — phase task specs (`P0.md`…`P9.md`) and `BLOCKERS.md`.
- [docs/cutover/CUTOVER.md](docs/cutover/CUTOVER.md) — owner cutover runbook.
- [docs/runbooks/backup-restore.md](docs/runbooks/backup-restore.md) — backup/restore drill runbook.
- [docs/release/desktop.md](docs/release/desktop.md) — Windows packaging, updater signing, release.
- [docs/mobile/MOBILE_SPIKE.md](docs/mobile/MOBILE_SPIKE.md) — mobile thin-client API review.
- [docs/api/](docs/api/) — generated OpenAPI/JSON Schema artifacts; [`schemas/mcp-tools.json`](schemas/mcp-tools.json).

## Repository layout

```
crates/
  atrium-core/        pure domain rules (state machines, goals, retries, review, budgets,
                      knowledge, split, board, design, renderer/visual rules, brief)
  atrium-contracts/   API/DTO/event/worker/renderer/capture/MCP schemas + deterministic export
  atrium-server/      Axum control plane: Postgres 17 (migrations 0001–0018), auth/RBAC, tokens,
                      queue/leases/events, runs/review gate, supervisor/budgets/knowledge,
                      artifacts, Design Studio, visual capture/proof, MCP, metrics, Ops API/UI,
                      updates, brief authoring/links
  atrium-worker/      headless executor: bounded command runner, git worktrees, OpenCode
                      adapter, run/merge/audit/render/proof handlers, update/sync helpers
  atrium-renderer/    renderer protocol v1 orchestrator + sanitizer/sandbox plans and
                      static-html / playwright-web / blazor-static adapter packages
  atrium-cli/         operator/agent CLI (health, bootstrap, tokens, projects/tasks/runs,
                      artifacts, ops backup/restore-drill)
apps/
  desktop/            Tauri v2 desktop suite (Hub, Design, Capture, Brief) with Rust auth/SSE
                      proxy, OS keyring/DPAPI storage, tray/multi-window/deep links
  extension/          MV3 Atrium Capture extension (overlay annotations, offline drafts,
                      recording/video/trace, pairing, side panel)
  ops/                Atrium Ops web UI (admin-only dashboard, built to `apps/ops/dist`)
packages/
  tokens/             design tokens, 4 built-in themes + custom theme schema, CSS compiler,
                      WCAG contrast checks, no-raw-color lint
  ui/                 shared React 19/Tailwind 4/Radix/shadcn primitives, shell and visual proof
  annotations/        shared capture/annotation schema + geometry helpers
deploy/
  wsl/                systemd/compose templates, security/runbook and smoke tooling (live smoke
                      owner-gated), update policy notes
  backup/             backup/restore scripts and live-restore checklist
scripts/
  legacy-import/      sanitized AgentAtrium/Redline export → Atrium import plan/write/verify CLI
  desktop-release/    channel manifests, checksum/signing checks, NSIS build wrappers
docs/                 plan, specs, ADRs, contracts, security, testing, runbooks, cutover, spikes
schemas/              generated MCP tool schema (mcp-tools.json)
```

## Local development

Project-local toolchains are documented in [`docs/TOOLCHAIN.md`](docs/TOOLCHAIN.md). On the
workstation used for the overnight build:

```bash
export PATH="/c/Users/eriki/.cargo/bin:$PATH"                  # Rust (1.100+)
export PATH="/d/dev/Atrium/.tools/win-x64/node:$PATH"         # Node 24.24.0 (project-local)
```

### Database

```bash
docker compose up -d --wait postgres     # Postgres 17 (see .env.example; port via ATRIUM_DB_PORT)
export DATABASE_URL='postgres://atrium:atrium@127.0.0.1:5432/atrium_dev'
export TEST_DATABASE_URL='postgres://atrium:atrium@127.0.0.1:5432/postgres'
```

The development database persists in a Compose volume. The test fixture uses the maintenance
database to create and drop an isolated database per server test. When changing the local port,
update both URLs. Run `bash scripts/check-dev-postgres.sh` to verify health and persistence
with a disposable Compose project on a local Docker socket.

### Rust workspace

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
cargo run -p atrium-contracts --example export_contracts   # regenerate docs/api/*
```

Server entry point: `cargo run -p atrium-server` (env keys in `.env.example`,
`deploy/wsl/server.env.example`, `deploy/wsl/worker.env.example`). Bootstrap the first owner via
`atrium-cli bootstrap-owner` or the `atrium_server::accounts::bootstrap_owner` entry point with the
password read from stdin/env (never argv).

### Frontend packages and apps

```bash
# each package/app is a standalone npm project with a committed package-lock.json
npm ci --prefix packages/tokens && npm run build --prefix packages/tokens
npm ci --prefix packages/annotations && npm run build --prefix packages/annotations
npm ci --prefix packages/ui && npm run typecheck --prefix packages/ui && npm test --prefix packages/ui && npm run build --prefix packages/ui
npm ci --prefix apps/desktop && npm run typecheck --prefix apps/desktop && npm test --prefix apps/desktop && npm run build --prefix apps/desktop
npm ci --prefix apps/ops && npm run typecheck --prefix apps/ops && npm test --prefix apps/ops && npm run build --prefix apps/ops
npm ci --prefix apps/extension && npm run typecheck --prefix apps/extension && npm test --prefix apps/extension && npm run build --prefix apps/extension
```

The Tauri desktop Rust workspace lives separately in `apps/desktop/src-tauri` (so root
`cargo test --workspace` never needs WebView libraries):

```bash
cd apps/desktop/src-tauri && cargo test --locked && cargo check --all-targets --locked
node scripts/desktop-release/build.mjs --mode debug --channel dev   # NSIS debug bundle (run from repo root)
scripts\desktop-release\dev-local.cmd   # local loop: build debug/dev, install current-user, launch (no CI/CD/updater)
```

Ops UI is served by the server at `/ops` from `ATRIUM_OPS_UI_DIR` (default `apps/ops/dist`) with a
strict CSP; API routes require an owner/admin session or owner/admin PAT (`ops:read`/`ops:admin`,
`ops:action` for mutations).

### Extension and legacy import helpers

```bash
npm test --prefix apps/extension
node --test scripts/desktop-release/tests/release-scripts.test.mjs
node --test scripts/legacy-import/tests/legacy-import.test.mjs
```

## Security and safety highlights

- Single server authority; workers/clients never access Postgres directly. Agent tokens are
  restricted to `/api/v1/worker/*` with scopes, project allowlists, lease ownership and token
  binding; PATs enforce scopes/read-only/project allowlists; cookie mutations require CSRF.
- Worker command execution uses bounded output/timeouts/process groups, isolated env/roots and
  git worktree isolation; untrusted text/visual evidence is delimited and redacted in prompts,
  events, audit and API outputs.
- Human-only gates: Design Studio decisions/handoffs, knowledge activation, Brief approval and
  visual proof confirmation never bypass verify/review policy or let visual/design tasks
  automerge; only Implementation tasks under full autonomy + verify + reviewer approval enqueue
  `merge_run` to `dev` (never `main`, never force).
- No secrets in the repository; test fixtures use clearly fake sentinels. Real signing keys,
  host config changes, WSL/Docker host mutations and archiving old repos require explicit owner
  approval.

## Cutover

Old repositories (`D:\dev\AgentAtrium`, `Z:\repos\redline`) remain untouched read-only references
until the owner executes the steps in [`docs/cutover/CUTOVER.md`](docs/cutover/CUTOVER.md) after
the environment-gated smoke items in [`docs/tasks/BLOCKERS.md`](docs/tasks/BLOCKERS.md) are
resolved. `main` is the release branch and is never pushed automatically; all autonomous work
stayed on `dev`.
