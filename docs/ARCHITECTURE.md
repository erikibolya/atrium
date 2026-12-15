# Atrium v2 — Architecture

## 1. System context

```
 Browser tab ──▶ Atrium Capture extension ──┐
 Desktop capture/hotkey ──▶ Atrium Desktop ──┼──▶ Atrium Server (control plane, Postgres)
 OpenCode runtime ──▶ Atrium Worker ◀────────┘         │
                          │                            ├── artifacts/blob store
                          └── toolchains/worktrees    ├── SSE/WebSocket events
                               (.NET/Node/Python/Rust) └── MCP/agent API
```

- **Atrium Server** is the only durable authority. It serves the API, realtime events, auth,
  artifact upload/download, MCP tools and Atrium Ops (technical dashboard).
- **Atrium Worker** is a sandboxed, headless executor. It runs on Linux/WSL/Docker and owns only
  scoped worker credentials and the checkout/worktree paths under its configured roots.
- **Atrium Desktop** (Tauri v2) is a thin multi-window client with local capture, offline drafts
  and OS integration.
- **Atrium Capture extension** (MV3) captures browser tabs/video/trace and uploads visual intake
  or proof to the server.
- **OpenCode** is the agent runtime; workers invoke it and stream progress/evidence back through
  the server.

## 2. Crates and apps

| Path | Purpose |
|---|---|
| `crates/atrium-core` | Domain types, state machines, validation, failure classification, deterministic scheduler/fair-share rules, prompt/evidence contracts — no I/O, no DB, no Axum. |
| `crates/atrium-contracts` | Wire DTOs, event envelopes, error codes, OpenAPI/JSON Schema, renderer adapter protocol, capture/annotation schema, worker protocol; shared by server, worker, CLI and Tauri desktop. |
| `crates/atrium-server` | Axum server, SQLx/Postgres migrations, repositories, auth/PAT/sessions/CSRF, task/run/loop services, queue claims/leases, artifact store, SSE/WS events, MCP, Ops APIs. |
| `crates/atrium-worker` | Worker runtime/headless binary: registration/heartbeat, claim loop, worktree service, command runner, OpenCode adapter, sandbox runner, renderer bridge. |
| `crates/atrium-renderer` | Generic preview/design adapter orchestrator + sandbox launcher; adapters are external processes. |
| `crates/atrium-cli` | Operator/seed/agent CLI (create project/task, token, export, diagnose). |
| `apps/desktop` | Tauri v2 shell and windows (Hub, Studio, Capture, Brief, Ops), tray/updater/keyring, local capture/annotation. |
| `apps/extension` | MV3 Chrome/Edge capture extension (successor to Redline extension). |
| `packages/tokens` | Canonical theme schema, built-in themes, CSS-variable compiler, contrast validator. |
| `packages/ui` | Shared React + Tailwind + shadcn/ui shell/panels/inspector/theme provider for desktop + Ops. |
| `packages/annotations` | Framework-free TS annotation geometry/schema shared by extension and desktop capture. |

## 3. Data and domain

### Core entities (target)
- `Account`, `Session`, `PersonalAccessToken`, `AgentToken`, `Invite`
- `Project`, `ProjectMembership`, `Role`, `AgentInstance`, `Worker`, `WorkerCommand`
- `TaskItem` (Backlog/Ready/Running/Review/Done/Blocked/Cancelled; kind: Implementation,
  DesignStudy, Audit, VisualTask; parent goal; priority; retry guidance; budgets; dependencies)
- `Run` (attempt, worker, branch, commit, verify output, feedback, cost, timestamps)
- `RunEvent` (append-only evidence)
- `ReviewDecision`/`Approval` (reviewer gate; automerge/human merge)
- `KnowledgeDocument` (project/role, proposal/active, citations, supersede history)
- `VisualCapture`, `VisualRound`, `Annotation` (screenshots/video/trace/annotations; linked to
  task/run)
- `DesignStudy`, `DesignVariant`, `DesignComment`, `DesignDecision` (human-only review/handoff)
- `Artifact` blob metadata + storage path/content hash (shared by visual evidence and design)
- `AuditEvent` (security/administrative audit) and `ProjectLoop` state.

### Spatial/annotation schema
All annotation coordinates are normalized to the natural image dimensions
(`x, y, width, height` or shape points + relative time for video) with explicit image/video
metadata. Shapes: rectangle, ellipse, arrow, freehand, numbered pin; note text lives in the side
panel, not burned into the canvas; rendered `annotated.png`/contact sheet is derived evidence.
One review/task has many rounds; one round is one submission/agent proof iteration.

## 4. Runtime flows

### 4.1 Task run
1. Client creates/queues a task (or capture converts to a visual task) with acceptance criteria,
   role, priority, budgets.
2. Server claims via transactional queue (SKIP LOCKED + lease) and dispatches worker command.
3. Worker ensures worktree (one per task run), renders prompt with project/role knowledge,
   invokes OpenCode, commits, runs project verify command or renderer adapter.
4. Worker streams progress/evidence; server persists `Run`, events, artifacts, cost and verdict.
5. Review gate: deterministic checks (verify, review policy, failure classification); automerge
   only when policy allows and checks pass. Review rejections create a new feedback signature and
   return task to Ready; repeated same signature/exhausted budgets split/block.
6. Design tasks stop at human Design Studio decision and never automerge.

### 4.2 Visual task / proof
1. Capture (extension/desktop) uploads image/video/trace + annotations as visual intake; user
   creates/updates a task or submits proof on an existing task.
2. Agent run receives original annotations as structured evidence; new proof round attached to run.
3. Review UI compares original annotations and latest proof; verify/review policy gates merge.
4. Design Studio uses the same artifact store but its own human selection workflow; approved
   variant creates an implementation task with a materialized reference copy.

### 4.3 Realtime and notifications
Server exposes SSE (or WebSocket) streams for project state, runs/events, worker presence and
notifications. Clients reconnect with `Last-Event-ID`; snapshots are always fetchable via API so
clients can recover from missed events. Desktop tray/extension side panel subscribe to
notifications (review ready, needs attention, agent finished, proof ready).

## 5. Security boundaries

- Server binds loopback/behind reverse proxy; TLS at proxy; strict CORS/CSRF; cookies
  `HttpOnly; Secure; SameSite`.
- Auth: Argon2id password hashing, session rotation, PAT/agent tokens stored hashed only,
  scoped project allowlist, rate limits, audit trail. Extension/desktop never hold owner secrets.
- Upload limits and MIME validation; images/video parsed safely; artifact paths checked under
  root with no symlink traversal; static previews served under restrictive CSP; HTML/SVG
  sanitization; no script execution in stored variants.
- Worker sandbox: worktree roots confined; toolchain processes run in isolated environments;
  renderer uses bubblewrap/Docker with read-only source snapshots, no network as configured,
  bounded address space/time/file descriptors; no host config/registry/Event Log writes.
- Secrets never enter prompts, events, logs or artifacts; redaction tests required.

## 6. Deployment (initial single-user local)

- Local Postgres 17 via Docker Compose for development; server + worker run under systemd in
  WSL2 for dogfooding, mirroring the proven Windows/WSL split from AgentAtrium.
- A single checkout per component; workers isolate task worktrees. Server and worker never share
  a working tree.
- Ops dashboard and health endpoints `/health/live`, `/health/ready`; structured logs;
  version/build commit reported by server and worker heartbeats.
- Backup/restore documented for Postgres + artifact root; deploy drain semantics carried over
  from AgentAtrium.

## 7. Technology choices

- **Rust** stable toolchain pinned in repo; Tokio + Axum for server; SQLx + Postgres migrations;
  Serde; `utoipa`/OpenAPI or schemars JSON Schema for contracts; `tracing` for logs.
- **Tauri v2** + **React + TypeScript + Vite** desktop clients; **Tailwind CSS 4 + shadcn/ui
  (Radix UI) + Lucide**; supporting TanStack Query, Zustand, react-hook-form/zod, cmdk, Recharts,
  CodeMirror 6, and @xyflow/react for Brief graphs. Rust commands for OS capture/tray/keyring.
- **Vanilla TypeScript/HTML/CSS** for the MV3 extension overlay; shared annotation/capture schema
  package with the desktop capture window.
- **Postgres 17** as the only durable database; no file-based session DB (Redline files become
  imported artifacts).
- **Playwright/Chromium** (or worker-managed browser) as the generic web render/screenshot
  adapter; .NET SDK as external toolchain for Razor/.NET projects.

## 8. Deliberately out of scope for v2 initial parity

Payment/cloud marketplace, external AI providers beyond OpenCode config, native iOS/Android
clients (API designed for them), real-time multi-user co-editing of annotations, arbitrary
plugin marketplace, SSO enterprise federation.
