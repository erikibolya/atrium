# Atrium v2 — Architecture Decisions

Status: accepted for P0 unless marked Proposed. Each decision can be split into an individual ADR
file when implementation details need revision; this file is the single source of truth for P0.

## ADR-001 — Rust workspace as the single core, Tauri desktop and TypeScript extension

**Decision.** Build the new Atrium as one repository with a Rust workspace:
`atrium-core`, `atrium-contracts`, `atrium-server`, `atrium-worker`, `atrium-renderer`,
`atrium-cli`; desktop clients are Tauri v2 apps in `apps/desktop`; the browser extension stays
MV3 TypeScript/JS in `apps/extension`. The old .NET AgentAtrium stays read-only until cutover.
.NET remains a *project toolchain* for .NET projects and the Razor design adapter, never the
platform core.

**Why.** Atrium is three weeks old, has one user (the author), and is about to change its UI
stack, renderer, auth and visual domain. A clean Rust workspace gives shared domain/contract
crates between server and desktop, small binaries, cross-platform desktop, and direct reuse of
Redline's Tauri shell and annotation JavaScript. This is the cheapest moment to choose the
long-term stack.

**Consequences.** All existing behaviour must be re-specified and re-tested; old code is a
reference, not a dependency. Rust toolchain is project-local/workspace-pinned (`rust-toolchain.toml`).

## ADR-002 — One authoritative control plane; workers are disposable executors

**Decision.** `atrium-server` is the control plane and single source of truth: Postgres schema,
projects, accounts/roles, tasks, runs, queue claims/leases, budgets, verification, review gates,
knowledge, audit, artifacts metadata, realtime events. Workers (`atrium-worker`) execute claims in
isolated worktrees/toolchains; they never own durable state or secrets beyond scoped worker tokens
and task input. Desktop/extension/browser clients talk only to the server API (plus uploads and
SSE/WebSocket). No client or worker talks to Postgres or another worker directly.

**Why.** Deterministic retries, audit, multi-client consistency and security. A "dumb broker" would
duplicate rules in clients and workers.

## ADR-003 — Complete authentication and authorization from day one

**Decision.** Ship the full auth model in P1/P2: accounts, sessions with HttpOnly cookies + CSRF
for browser/desktop webviews, personal access tokens (PAT) with project scopes and read-only
flag, agent/worker tokens restricted to worker endpoints, role/membership model (owner, admin,
project manager/member/developer/viewer/tester or simplified equivalent), invite/reset links,
rate limiting, audit log and revocation. Desktop stores tokens in OS keyring/DPAPI; extension
stores only a scoped PAT (never an owner/admin token) and requests origin-scoped host permission.
SSO/OIDC and mobile device login are later extensions, not retrofits.

**Why.** Retrofitting auth into every endpoint and UI is expensive and error-prone. Redline already
proved the PAT/agent-token split; Atrium adopts it under a clean model.

## ADR-004 — Task, run and loop state are deterministic and persisted

**Decision.** Task lifecycle, run lifecycle, supervisor loop, retry/failure classification,
repeated-failure gate, review gate, split/goal relationships and budgets live in `atrium-core`
pure rules and `atrium-server` persistence/transactions. The loop is a deterministic scheduler,
not a prompt. Infrastructure-shaped failures (worker offline, worktree, timeout, lease loss,
sandbox/render environment) are classified by one shared rule and excluded from task-attributable
failure streaks. One git worktree per task run; reused clean task branches sync with the default
branch; conflicts stay for the builder.

## ADR-005 — Visual intake and visual proof are first-class task evidence

**Decision.** Add a visual domain shared by extension, desktop capture and tasks:
`VisualCapture`/`VisualRound`/`Annotation` (image/video/trace, normalized coordinates, URL,
viewport, timestamps) linked to a task or a run. A task's agent runs can attach proof rounds
(new screenshot/video/design variant) which are shown next to the original annotations in review.
Visual proof itself never authorizes an automerge: automerge remains gated by verify + reviewer
policy, with an optional visual-acceptance policy. **Design Studio is human-only**: variants are
rendered for a human choice; approving a variant creates an implementation task and never merges
a design branch automatically.

**Why.** Redline proved annotate → agent round → confirm is useful, but it had its own server,
queue and auth. Atrium must own the task/run truth while reuse Redline's capture/annotation UX.

## ADR-006 — One artifact/blob store; separate domain models and gates

**Decision.** All binary/visual artifacts (captures, annotated images, video/frames/contact sheets,
trace, design variants HTML/CSS/component, preview screenshots) live in one server-managed blob
store with content hash, MIME, size caps, retention, quota, access checks and cleanup. Design
variants and visual evidence keep separate tables, state machines and review gates.

**Why.** Avoid duplicate upload/permission/retention/backup code while keeping human design
approval and task visual proof semantically distinct.

## ADR-007 — Generic, isolated renderer adapter protocol

**Decision.** The design/preview renderer is not .NET-specific. `atrium-renderer` orchestrates
external adapter processes through a versioned JSON protocol:
`validate → build/serve → render/capture → normalized manifest (variants + assets + metadata)`.
Adapters run in worker sandboxes (bubblewrap/Docker/process as configured) with bounded CPU,
memory, address space, time and file size. First-party adapters: `static-html`, `playwright-web`
(headless Chromium over a built or served web app), `blazor-static` (.NET/Razor external
toolchain). Future adapters for Next/Vite/Svelte/native/mobile are added without changing the
server or Design Studio UI. Never copy stale committed CSS; rebuild from source or fail with an
actionable infrastructure error.

**Why.** Atrium must develop any software, not just itself. Redline/AgentAtrium lessons (bwrap
limits, dotnet path, Tailwind, OOM, stale renderer) become generic adapter contract tests.

## ADR-008 — Tauri v2 desktop suite as multi-window clients; web becomes Atrium Ops

**Decision.** The primary human UI is the Atrium desktop app (Tauri v2, Rust backend + WebView),
with modules/windows: Hub/Board, Studio, Capture, Brief and later Ops. Reuse Redline's tray,
updater, profiles and window patterns; share Rust crates with the server for types/contracts.
Initially the desktop shell may host web UI routes in WebView while dedicated UI is built; the
long-term goal is a native-feeling thin client over the API with local capture/offline drafts.
The existing Blazor web UI is a temporary fallback; long-term web is **Atrium Ops** — a technical
admin dashboard (services, workers, queue, logs, metrics, alerts, tokens), not the developer/
product UI. Mobile (iOS/Android) is a later thin client over the same API.

## ADR-009 — OpenCode and toolchains are external runtimes invoked through workers

**Decision.** OpenCode remains the agent runtime, invoked by workers through a versioned adapter;
no scheduling logic lives in OpenCode prompts. Project profiles declare stack, toolchains, verify
command and preview/render adapter. The worker executes claims with bounded leases and heartbeat.
Agent prompts are rendered server-side from task, project/role knowledge and evidence, with
strict byte caps and citations; knowledge proposals stay human-approved except the explicit
orchestrator auto-curator path.

## ADR-010 — Naming and repository policy

**Decision.** Product/suite name: **Atrium**. Sub-brands: Atrium Design (formerly called Studio),
Atrium Capture, Atrium Brief, Atrium Ops. Repository lives at `https://github.com/erikibolya/atrium`
(public, MIT licensed). Old `AgentAtrium` and `redline` repos stay untouched/read-only until
cutover; they are archived/deleted after parity as agreed by the owner. Domain/app-id verification
and trademark check are follow-ups before public release.

## ADR-011 — Frontend stack: React + TypeScript + Vite + Tailwind CSS 4 + shadcn/ui

**Decision.** The Tauri v2 desktop apps (Hub, Atrium Design, Atrium Capture desktop window,
Atrium Brief) and the Atrium Ops web dashboard use **React + TypeScript + Vite**, styled with
**Tailwind CSS 4** and **shadcn/ui** components built on **Radix UI** primitives, with **Lucide**
icons. Supporting libraries: TanStack Query (server state), Zustand (local UI state),
react-hook-form + zod (forms), cmdk (command palette), Recharts (metrics/charts), CodeMirror 6
(logs/JSON/diff editors), and @xyflow/react for Atrium Brief node graphs when that phase starts.
The MV3 extension (`apps/extension`) stays **vanilla TypeScript/HTML/CSS** so the injected
overlay has no framework runtime; annotation geometry/schema modules are shared TS packages with
the desktop capture window. No heavy component framework (MUI/Mantine/Chakra/Bootstrap); we own
the small shadcn component source in-repo and apply Atrium design tokens.

**Why.** Tauri v2 works natively with any web frontend, React has the strongest ecosystem and
agent tooling, Radix provides accessible keyboard/dialog/menu primitives, and Tailwind keeps the
existing Atrium design language while avoiding theme-override fights. Ops dashboard shares the
same stack and build pipeline as the desktop clients.

## ADR-012 — Unified token-based design system and user themes across all Atrium surfaces

**Decision.** One shared Atrium design system (`docs/DESIGN_SYSTEM.md`) governs Atrium Hub,
Atrium Design, Atrium Capture (desktop + extension UI), Atrium Brief and Atrium Ops. Visual
character: compact, precise, panel-based productivity UI inspired by Adobe desktop apps. Theming
is VS Code-like and token-driven: every component consumes semantic CSS variables (`--atrium-*`)
from one validated theme schema in `packages/tokens`; shared React primitives live in
`packages/ui` (Tailwind 4 + shadcn/ui/Radix); annotation geometry/theme CSS is shared with the
vanilla-TS extension. Built-in themes: Atrium Dark (default), Atrium Light, Atrium Brand (corporate
Atrium Teal accent seed) and High Contrast; users can select System-follow, override accent or
create/import/export/save custom themes synced per account (cached locally for startup/offline).
Theme changes update Tauri window chrome/background from the same tokens. Contrast validation,
theme schema tests and a no-raw-color lint are required.

**Why.** A single visual language makes separate apps feel like one suite, avoids duplicated
styling across projects, and lets users work in dark/light/brand or personal color schemes
consistently across every window and surface.
