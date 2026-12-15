# Atrium

Atrium is a self-hosted operations platform for autonomous AI agents: projects, tasks, runs,
verification, review, budgets, knowledge and visual collaboration. It is the successor to
AgentAtrium and Redline, rebuilt from day one as a Rust workspace with Tauri desktop clients and a
browser capture extension.

The name **Atrium** is the umbrella brand:

- **Atrium** — control plane, API, server and workers (`atrium-server`, `atrium-worker`).
- **Atrium Design** — human-only visual design review: briefs, variants, previews and decisions.
- **Atrium Capture** — browser extension and desktop screenshot/video annotation for visual tasks
  and visual proof (successor to Redline).
- **Atrium Brief** — authoring workspace for briefs, flowcharts, machine/dependency graphs and
  design proposals (later phase).
- **Atrium Ops** — technical admin dashboard: services, workers, queues, logs, metrics and health.

Old repositories (`D:\dev\AgentAtrium`, `Z:\repos\redline`) are read-only references during the
v2 build. They are archived after parity and cutover.

## Start here

- [docs/PLAN.md](docs/PLAN.md) — phased long-term plan and agent-sized task backlog.
- [docs/SPEC.md](docs/SPEC.md) — product specification and behaviour.
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — components, crates, data flow, security boundaries.
- [docs/FEATURE_INVENTORY.md](docs/FEATURE_INVENTORY.md) — reusable features from AgentAtrium and
  Redline mapped to Atrium v2 phases.
- [docs/ADR.md](docs/ADR.md) — architecture decisions made before implementation.
- [docs/TESTING.md](docs/TESTING.md) — testing rules and acceptance gates.
- [docs/DESIGN_SYSTEM.md](docs/DESIGN_SYSTEM.md) — unified Atrium design language, tokens and user theming.
- [docs/PROGRESS.md](docs/PROGRESS.md) — rolling autonomous build checkpoint.

## Repository layout (target)

```
crates/
  atrium-core/        domain types, state machines, rules
  atrium-contracts/   API/DTO/event/adapter protocol types
  atrium-server/      Axum control plane, Postgres, queue, auth, realtime
  atrium-worker/      headless executor (worktrees, sandbox, commands, OpenCode)
  atrium-renderer/    generic preview/render adapter runner
  atrium-cli/         operator and agent CLI
apps/
  desktop/            Tauri v2 shell and windows (Hub, Design, Capture, Brief)
  extension/          MV3 browser extension (Atrium Capture)
packages/
  tokens/             theme schema, built-in themes, CSS variables, contrast tools
  ui/                 shared React + Tailwind + shadcn/ui primitives and shell
  annotations/        shared TS capture/annotation geometry + schema
docs/
  PLAN.md SPEC.md ARCHITECTURE.md FEATURE_INVENTORY.md ADR.md TESTING.md DESIGN_SYSTEM.md
  tasks/              phase task specs and acceptance criteria
```

Nothing in this repository is implemented yet beyond the plan. P0 establishes the workspace, CI,
toolchain and contracts before any feature code is merged.
