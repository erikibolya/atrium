# Atrium — agent notes

This is the contract for every agent working in this repository.

## Product

Atrium is a self-hosted operations floor for autonomous AI agents: projects, tasks, runs,
verification, review, budgets, knowledge and visual collaboration. It replaces AgentAtrium and
Redline. Sub-brands: **Atrium Design** (human-only visual design review), **Atrium Capture**
(browser extension + desktop screenshot/video annotation), **Atrium Brief** (authoring),
**Atrium Ops** (technical admin dashboard).

## Stack

- Rust workspace: `atrium-core`, `atrium-contracts`, `atrium-server` (Axum/Tokio/SQLx/Postgres),
  `atrium-worker`, `atrium-renderer`, `atrium-cli`
- Tauri v2 desktop (`apps/desktop`) with React + TypeScript + Vite, Tailwind CSS 4, shadcn/ui
  (Radix), Lucide; supporting TanStack Query, Zustand, react-hook-form/zod, cmdk, Recharts,
  CodeMirror 6
- MV3 extension (`apps/extension`) in vanilla TypeScript/HTML/CSS + shared `packages/annotations`
- Shared frontend packages: `packages/tokens` (themes/CSS variables/contrast), `packages/ui`,
  `packages/annotations`
- PostgreSQL 17; OpenCode is the agent runtime; Playwright/Chromium generic web renderer adapter
- Old repos `D:\dev\AgentAtrium` and `Z:\repos\redline` are read-only references until cutover;
  never modify them.

## Commands

```bash
# Rust (requires Rust stable; may be absent on the local Windows host — CI is authoritative)
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets

# Local Postgres 17
docker compose up -d --wait postgres

# Tokens / frontend packages (when present)
npm test --prefix packages/tokens
```

## Architecture rules

- `atrium-core` is pure domain rules: no I/O, async runtimes, databases or web frameworks.
- `atrium-server` is the only durable authority (Postgres, queue/leases, auth, audit, artifacts,
  realtime events). Workers are disposable executors with scoped credentials only; never let
  clients or workers access Postgres or another worker directly.
- One deterministic supervisor loop; never implement "keep going" as a prompt.
- One git worktree per task run; reused clean task branches sync with the default branch; dirty or
  conflicting worktrees stay untouched for the builder.
- Failure classification is shared: infrastructure-shaped failures (worker/OpenCode offline,
  worktree, lock/DLL issues, timeouts, lease loss, sandbox/render environment, artifact IO) never
  consume task attempts and never stop the repeated-failure gate. Review rejections with a new
  feedback signature return the task to Ready automatically; repeated same signature with no
  progress, exhausted budget or configuration failure splits/blocks.
- Visual proof never bypasses verify/review; Design Studio is human-only and never automerges a
  design branch. One artifact/store layer with separate design vs visual-evidence domain models.
- Auth is complete from P1: accounts, sessions+CSRF, PATs with project scopes/read-only, agent
  tokens restricted to worker routes, roles/memberships, invites/reset, rate limits, audit.
- All UI surfaces use `packages/tokens` semantic variables and shared `packages/ui` primitives;
  no raw colors outside theme/token files. Built-in themes: Atrium Dark (default), Atrium Light,
  Atrium Brand (Atrium Teal seed `#14B8A6` / `#0F766E`), High Contrast; users can create custom
  themes synced per account.

## Testing rules

- No feature without tests of its user-visible path and persisted state.
- No bug fix without a regression test that fails on old code.
- DB/queue/auth tests use real Postgres (never mocked transactions or fake retries in SQL).
- Security tests: secret redaction, project isolation, token scopes/CSRF, upload/path safety,
  sandbox containment, infrastructure-vs-task failure classification.
- UI tests assert rendered text/classes/geometry and persisted state, not just handler calls.
- Keep `docs/TESTING.md` and `docs/PLAN.md` checkboxes/task specs up to date.

## Workflow (autonomous orchestration)

- Integration branch: `dev`; `main` is release. Feature/fix branches optional; small autonomous
  work integrates on `dev` with conventional commits. Push `dev`; do not force-push; never push
  secrets. CI must pass on `dev` before `main` is updated.
- Task IDs (`P0-01`, `P1-03`, ...) come from `docs/PLAN.md`; specs live in `docs/tasks/`.
- Subagents own disjoint files/directories; the orchestrator reviews diffs, runs tests, commits
  and pushes. Subagents do not run git push.
- Update `docs/PLAN.md` checkboxes only when acceptance criteria are actually verified.
- If uncertain or blocked, record the blocker in `docs/tasks/` and continue with non-blocked work;
  never weaken tests or fake state.
- Never commit secrets, `.env`, tokens or credentials. Project-local tooling only; do not modify
  host registry, PATH, WSL config or old repos without explicit owner approval.
