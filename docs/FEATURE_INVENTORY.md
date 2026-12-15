# Feature Inventory — AgentAtrium + Redline → Atrium v2

Inventory of reusable behaviour from the two reference repos. “Port” means reimplement in Rust/TS
with tests; “Adopt concept” means keep the data/UX idea with a clean model; “Retire” means do not
carry forward.

## AgentAtrium (old .NET repo `D:\dev\AgentAtrium`)

| Area | Existing behaviour | v2 phase | Disposition |
|---|---|---|---|
| Projects/roles/agents/desks/teams | project setup, roster, capacities, temporary boosts | P1/P3 | Port core concepts |
| Auth/ACL | accounts, admin roles, project access, cookies | P1 | Port + extend with PAT/agent tokens |
| Task lifecycle/board | statuses, tabs, priorities, search, goals/children, retry guidance, delete cleanup | P1/P3/P6 | Port (fix goal-tab projection) |
| Orchestrator/split | goal decomposition, ReviewFeedbackSplit, parent/child derivation | P3 | Port rules |
| Supervisor loop | deterministic scheduler, fair-share pool, wake signals, pause/stop/drain | P2/P3 | Port rules into core |
| Failure gates | failure classifier, repeated-failure gate, infra budget, retry backoff | P2/P3 | Port shared classifier |
| Queue/leases | Postgres SKIP LOCKED-style claims, leases, recovery | P1/P2 | Port transaction design |
| OpenCode runtime | sessions, SSE/live, prompts with knowledge/citations/caps | P2/P3 | Adopt + clean adapter |
| Workers | registry, heartbeat, commands, WSL/systemd layout, self-update | P2 | Port/redesign |
| Worktrees | one per run, reuse sync with dev, branch cleanup, commit verification | P2 | Port |
| Verify/review gate | verify command, reviewer agent, full autonomy/human approval, merge to dev | P2/P3 | Port semantics |
| Run evidence | events, prompt, diff, verify output, cost/tokens | P2 | Port |
| Budgets/boosts | project/daily/task caps, temporary capacity boosts | P3 | Port |
| Knowledge | project/role docs, proposal/active, citations, auto-curator, caps | P3 | Port |
| Audits/remediation | read-only audit reports + remediation tasks | P3 | Port |
| MCP | read-only project/task/knowledge/etc. tools | P3 | Port + visual/agent tools |
| Design Studio | briefs, variants, human decision, handoff, preview/render | P4/P5 | Port into generic renderer |
| Design renderer | Razor/static adapters, sandbox, Tailwind, artifacts | P4 | Rebuild generic adapter protocol |
| Knowledge UI/deletion | proposal inbox, curation, task delete cleanup | P3/P6 | Port |
| Metrics/office | read models, pixel office | P3/P7 | Metrics port; office optional later |
| Deployment/drain | deploy gate, maintenance drain, backup/restore docs | P2/P7 | Port concept |
| Localization EN/CS | UI text catalogs | P6 | Port as desktop i18n |

## Redline (old Rust/Tauri repo `Z:\repos\redline`)

| Area | Existing behaviour | v2 phase | Disposition |
|---|---|---|---|
| Extension capture | MV3 toolbar/side panel, visible-tab screenshot, frozen overlay, annotation tools, undo/redo, drafts | P5 | Port extension code to `apps/extension` |
| Extension recording | tabCapture/MediaRecorder, debugger trace console/network/actions, redaction, caps | P5 | Port (behind explicit click) |
| Video annotation | timeline, frame step, timecoded notes/ghost markers, contact sheet/frames | P5 | Port |
| Annotation model | shapes/notes, normalized coordinates, review.md/annotated.png | P5 | Port as shared schema |
| Offline export | folder/ZIP with review.md, annotations.json, AI-PROMPT.md | P5 | Keep as fallback |
| Visual review UI | session rounds, history viewer, STOP/confirm, handoff status | P5/P6 | Reimplement inside Atrium evidence/task UI |
| Server sessions/rounds | file-based JSON sessions, HTTP API | P5 | Replace with Postgres/API; import optional |
| Agent bridge/queue | claims/leases/workers, OpenCode dispatch, branch worktrees | P2/P5 | Concepts covered by Atrium worker; retire separate bridge |
| Device routing/fallback | assigned agent/device, presence, fallback rules | P3 | Port into worker capacity/routing |
| Auth | users/sessions/CSRF/PAT/agent tokens/invites/reset | P1 | Port model into Rust server |
| Multi-user collaboration | project memberships, comments, notifications | P1/P3/P5 | Port |
| Desktop app | Tauri v2 tray, updater, profiles, local server embed | P6 | Rebuild as Atrium Desktop, reuse patterns |
| Agent tray app | bridge install/login/status window | P6 | Fold into Atrium Desktop/worker status |
| Server/browser capture | Docker Chromium screenshot endpoint | P4/P5 | Generic Playwright adapter/capture service |

## Retired / not carried forward

- AgentAtrium Blazor UI as the primary developer/product UI (kept temporarily as fallback/ops).
- AgentAtrium .NET server/core/worker infrastructure and EF migrations (reimplemented in Rust).
- Redline standalone server, MCP surface, file-session store, Python legacy server, separate
  agent tray/bridge process and separate desktop product brand.
- Redline auto-merge/handoff integration as a separate service (Atrium owns tasks/merge).

## Live correctness lessons to encode as tests

- Worker isolation: never write host user config/registry/PATH/Event Log; enforce
  `DOTNET_ADD_GLOBAL_TOOLS_TO_PATH=false`; sandbox boundaries and path containment.
- Supervisors: fair-share scheduling snapshot publication race; repeated-failure classification;
  review-rejection auto-return only on new feedback signature with progress.
- Worktrees: clean reused branch sync; conflicts stay untouched; stale worktrees cleanup.
- Design renderer: bubblewrap user namespace limits (no low per-UID `RLIMIT_NPROC`), correct
  `dotnet` resolution/mount, adequate virtual address space/GC caps, Tailwind rebuilt from source,
  artifact store permissions, sandbox/IO failures classified as infrastructure, renderer self-update
  keeps binaries and renderer in sync.
- UI/state projections: children never own board tabs; parent goal with active children visible in
  In progress; tab counts equal rendered cards; retries never fabricated in DB.
