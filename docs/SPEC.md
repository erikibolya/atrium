# Atrium v2 — Product Specification

This is the concise behavioural contract for v2. Detailed feature inventory and task acceptance
criteria live in `FEATURE_INVENTORY.md`, `PLAN.md` and `docs/tasks/`.

## 1. Product

Atrium is a self-hosted operations floor for autonomous AI agents. Humans define projects, tasks
and visual briefs; a deterministic supervisor schedules isolated workers running OpenCode;
verification, review and human gates decide what merges. Every visual change can be captured,
annotated and proven visually.

## 2. Roles

- **Owner/Admin** — global administration, tokens, users, services, Ops.
- **Project manager** — project settings, memberships, budgets, loops, knowledge approval.
- **Member/developer** — create/queue tasks, review, run actions, design decisions.
- **Viewer/tester** — read and capture/comment; later fine-grained capture submission.
- **Worker/Agent** — scoped machine identity; only claims/executes commands for allowed projects.

## 3. Task lifecycle

`Backlog → Ready → Running → Review → Done`, with `Blocked` and `Cancelled` branches.
- Goals may have child tasks (split/orchestrator delegation); parent status is derived from
  children (open children keep goal open; all closed → Done) and must not hide active steps in
  the board.
- A task carries priority, role, acceptance criteria, optional dependencies/work scope, budgets,
  retry guidance, branch/base, source design study and/or visual evidence.
- Verify failures and review rejections follow the deterministic retry gate: a new feedback
  signature returns the task to Ready with feedback; repeated same signature/no progress,
  exhausted attempts/budgets or configuration failure blocks for a human. Infrastructure
  failures are excluded and retried on the infrastructure budget.
- The board has Queued, In progress, Failed, Done tabs with search and goal expansion; every
  action is also available through API/MCP and desktop.

## 4. Runs and workers

- One worktree per task run; workers register, heartbeat, advertise capabilities/toolchains,
  claim via durable leases, and stream events.
- OpenCode is the agent runtime; prompts include project/role knowledge with citations and caps.
- Verification runs the project's declared verify command in the worker; design tasks run the
  renderer adapter instead. Verify output, diff, cost and artifacts are persisted as run evidence.
- Automerge policy (full autonomy) only after verify + reviewer approval; human approval mode
  requires a decision. Design branches/tasks never automerge.

## 5. Visual intake, proof and Design Studio

- **Capture:** browser extension and desktop hotkey capture screenshots or video, freeze/annotate
  with rectangles/ellipses/arrows/freehand + panel notes, optional trace, zoom/pan, undo/redo,
  drafts; offline export remains available as fallback. Captures can create a task or attach to
  one.
- **Visual proof:** agent runs attach proof rounds (screenshot/video/annotations) to their run;
  review shows original annotations beside proof; visual proof is evidence, not an automerge
  bypass.
- **Design Studio (human-only):** visual change → brief (edit/approve) → design task → rendered
  variants with manifest/preview (desktop/tablet/phone widths, fullscreen/resizable) → human
  selects/approves/rejects/revision → implementation task with reference copy; no automerge of
  design branches.
- **Generic rendering:** design/preview adapters are stack-agnostic external processes; first
  adapters cover static HTML, web via headless Chromium/Playwright, and Razor/Blazor via .NET
  toolchain.

## 6. Knowledge, budgets, audit, metrics

- Project/role knowledge exists as Proposed/Active documents with citations, caps and human
  approval; only the trusted orchestrator auto-curator may update the four stable guideline
  documents with supersede history and audit.
- Budgets: project/daily/task caps, cost/token accounting, temporary capacity boosts.
- Audit tasks produce read-only reports + optional remediation tasks. Metrics read models cover
  throughput, cost, failures, runs and office status.
- All state changes emit persisted events; UI/desktop/Ops projections read the same snapshot.

## 7. Clients and surfaces

- **Atrium Desktop (Tauri):** primary human UI — Hub/Board, Studio, Capture, Brief (later),
  needs-attention, run evidence, settings, notifications/tray/updater.
- **Atrium Capture extension:** browser capture/annotation and quick task/proof submission;
  origin-scoped server permission and scoped PAT.
- **Atrium Brief:** authoring briefs, flowcharts, dependency graphs and proposals → tasks.
- **Atrium Ops (web):** admin-only technical dashboard — service/worker health, queue,
  running/stuck runs, logs, alerts, storage, token management; no product workflow.
- **API/MCP/CLI:** first-class access for agents, scripts and future mobile clients.

## 8. Definition of done for v2 parity

Old AgentAtrium and Redline workflows are covered by automated tests or explicitly retired:
projects/tasks/runs/verify/review/autonomy loop, workers/worktrees/sandbox, auth/roles/tokens,
knowledge/budgets/audits/metrics, Design Studio human loop, visual capture/annotation/proof,
desktop suite, Ops dashboard, backup/restore, docs. Atrium v2 runs its own development before the
old repositories are archived.
