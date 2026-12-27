# Atrium v2 — Threat Model v1 & Secret-Handling Rules

Status: P0-06 baseline (threat model v1). Binding for all phases until revised; changes that alter
a trust boundary or credential model require an ADR update. Wire-level rules referenced here
live in `docs/CONTRACTS.md`.

Scope assumptions for v1: single-owner/self-hosted deployment, server bound to loopback or
behind a TLS reverse proxy, server + worker in WSL2/Linux (Docker Postgres), Tauri desktop on
Windows, MV3 extension in Chrome/Edge. Multi-user project membership and machine tokens are in
scope; public multi-tenant hosting, SSO/OIDC, mobile clients and untrusted third-party adapters
are out of scope until explicitly hardened. Project source code, dependencies, rendered HTML,
captured web pages, uploaded traces/logs and agent/model output are **untrusted data**.

## 1. Assets

| Asset | Why it matters | Where it lives |
|---|---|---|
| Source code, branches and worktrees | IP, unreviewed/malicious changes, build integrity | Server git remotes/worktree roots on worker; Postgres branch/commit metadata |
| Credentials and secrets | Account takeover, lateral movement, data loss | Password hashes, session hashes, PAT/agent token hashes in Postgres; worker token files; desktop OS keyring; extension storage; CI secrets; signing/updater keys; DB URL |
| Visual captures, proofs and design artifacts | Private screenshots/video/traces may contain PII/session data, secrets or internal UI | Artifact blob store, Postgres metadata, browser/desktop local drafts |
| Postgres database | Single source of truth for projects, tasks, runs, audit, knowledge, budgets | Postgres 17 (dev compose, prod service) |
| Host (Windows + WSL2 + Docker) | Registry/PATH/profile/Event Log/WSL config, other repos, credentials, containers | User workstation and WSL distro |
| Agent runtime and toolchains | Execute untrusted project code and model instructions; can leak secrets or escape sandbox | Worker sandbox (OpenCode, .NET/Node/Python/Rust toolchains, Chromium/Playwright, adapters) |
| Audit log and realtime stream | Accountability, incident reconstruction, notification integrity | Postgres audit tables, SSE/WebSocket feeds |
| Availability and budgets | Loops, queue, artifacts and spend caps | Supervisor loop, Postgres, blob store, worker capacity |

## 2. Actors and trust levels

| Actor | Trust | Notes |
|---|---|---|
| Owner / Admin | High (global admin, Ops, token/user management) | Still subject to CSRF, audit and least-privilege; separate accounts, no shared passwords |
| Project manager | Medium-high (project settings, memberships, budgets, knowledge approval) | Scoped to member projects; cannot read other projects or Ops secrets |
| Member / developer | Medium (tasks, runs, review, captures, design decisions) | Project-scoped; can attach proof/annotations; cannot approve knowledge alone |
| Viewer / tester | Low (read + capture/comment) | Must not mutate tasks/runs/design decisions unless explicitly granted |
| PAT (human automation) | Configurable, least privilege | Scoped projects + scopes + read-only flag + expiry; never implies global admin unless explicit |
| Agent token / worker | Low, machine identity | Restricted to worker endpoints and bound worker/project allowlist; holds only task input and its own token |
| Extension | Untrusted browser context | Stores only origin-scoped scoped PAT, never owner/admin session; overlay has no framework runtime; page content is untrusted |
| Desktop client (Tauri) | Trusted binary, untrusted WebView content | Tokens in OS keyring/DPAPI; Rust commands validate input; WebView cannot access filesystem/network arbitrarily |
| External web page / rendered project / preview | Untrusted active content | May contain scripts, prompt injection, exfiltration attempts, malicious HTML/CSS/SVG or project code |
| Worker / OpenCode / toolchains / renderer adapters | Untrusted execution (compromised or buggy) | Disposable, sandboxed, no durable state, no PostgreSQL/other worker access, scoped token only |
| Reverse proxy / network | Semi-trusted boundary | Terminates TLS; forwards to loopback server; must set/forward trusted headers safely |
| Supply chain / dependencies / CI | Potential compromise vector | Lockfiles, pinned toolchains, least-privilege CI, signed updates |

## 3. Trust boundaries

```
 Browser tab (untrusted web page)      Desktop WebView (untrusted UI content)
        │ extension overlay                   │ Tauri IPC (allowlisted commands)
        ▼                                     ▼
 Atrium Capture extension  ──HTTPS──▶  Atrium Desktop (Rust core, keyring)
        │  scoped PAT                        │ session/PAT (keeper)
        └──────────────┬─────────────────────┘
                       ▼
        ┌──────────────────────────────┐        Atrium Ops (web, admin-only)
        │ Atrium Server / API  (TLS)  │◀──────────────┘
        │ auth, ACL, queue, audit     │
        └───────┬──────────────┬───────┘
                │ SQLx         │ content-addressed artifacts
                ▼              ▼
           PostgreSQL 17   Artifact blob store (server-managed, access-checked)
                ▲
                │ HTTPS worker protocol (agent token, lease token)
        ┌───────┴──────────────────────────────────────────────┐
        │ Atrium Worker (sandboxed executor, WSL/Linux/container)│
        │  ├── worktree root (confined)                          │
        │  ├── OpenCode runtime (prompt/stream; no server creds) │
        │  ├── toolchain processes / renderer adapter processes  │
        │  └── sandbox: bubblewrap / Docker / process (bounded)  │
        └───────────────────────────────────────────────────────┘
```

Boundary rules:

- Clients and workers talk **only** to the server API (plus artifact upload/download/SSE/WS).
  Nothing but the server connects to Postgres; workers never talk to another worker or a client.
- The server never executes project code, renders untrusted HTML or runs OpenCode/toolchains.
- The worker sandbox treats project source, OpenCode output and rendered previews as hostile.
- Preview/variant HTML/CSS/SVG is untrusted active content and is served sandboxed with restrictive
  CSP on a separate/isolated origin or opaque iframe sandbox; it never runs on the app origin.
  Brief clickable prototypes load from the read-only `atriumproto:` Tauri protocol in a
  `sandbox="allow-scripts"` iframe (no `allow-same-origin`) with a `default-src 'none'` /
  `connect-src 'none'` response CSP and a 45 KiB payload cap; the app CSP only adds the frame source.

## 4. Risks and mitigations

### 4.1 Authentication, sessions, CSRF, rate limiting and revocation

Risks: credential stuffing/brute force, session fixation/hijacking, stolen cookies via XSS,
CSRF on state-changing requests, unbounded token guessing, stale sessions after role change or
password reset.

Mitigations:

- Passwords: Argon2id (calibrated memory/iterations, per-password salt) with a server-side
  pepper option; constant-time verification; minimum length + breached/common-password checks at
  registration/change; no password hints or logs. Auth responses are uniform; login failures are
  audited and rate-limited.
- Sessions: opaque 256-bit random IDs stored hashed; `atrium_session` cookie `HttpOnly; Secure;
  SameSite=Lax; Path=/` (dev loopback `Secure` opt-out only via explicit dev flag). Rotate on
  login, password change, role/privilege elevation and privilege-sensitive events; idle + absolute
  expiry; logout revokes server-side; password change/reset revokes other sessions.
- CSRF: double-submit token (`atrium_csrf` cookie + `X-CSRF-Token`) bound to session on all cookie
  unsafe methods including login/logout; `Origin`/`Sec-Fetch-Site` allowlist; strict CORS with no
  wildcard + credentials; JSON-only mutations (no cross-site simple form content types).
  `SameSite=Lax` is defense-in-depth, not the only control. See CONTRACTS §3.1.
- Rate limits: login and password reset by IP+account with exponential backoff; token auth
  failures; invite acceptance; upload endpoints; MCP/tool calls; SSE connects. Return `429
  rate_limited` with `Retry-After`; audit repeated trips; limits are enforced server-side and
  survive worker/client retries.
- Invites/reset links: 256-bit random single-use tokens stored hashed, short TTL (e.g. 30 min,
  configurable), invalidated on use/password change/admin revoke; no user enumeration (always the
  same response); email/URL never includes auto-login credential beyond the one-time token.
- Revocation: session, PAT, agent token, worker and invite revocation take effect immediately
  server-side (checked per request); realtime streams and long-polls re-check auth and close on
  revocation; token rotation revokes the old token atomically; sign-out-everywhere and admin
  session revocation in Ops (P7).
- Audit: every login success/failure, logout, password change, invite/reset, token create/rotate/
  revoke, role/membership change, admin/Ops action, upload rejection and security-relevant denial
  writes an `AuditEvent` (actor, action, resource/project, request_id, outcome, coarse IP/user
  agent hash — never secrets or raw tokens). Audit rows are append-only with restricted DB grants
  and included in backups.

### 4.2 Project isolation and authorization (IDOR)

Risks: cross-project reads/writes via guessed IDs, over-broad queries, worker/agent token reading
other projects, role escalation, existence leaks.

Mitigations:

- Every repository query is scoped by `project_id` and membership/allowlist; no endpoint accepts
  an unvalidated parent id without checking ownership and parent-child consistency (e.g. task,
  run, artifact, capture, round, design study, knowledge doc).
- Enforce the 401/403/404 policy in CONTRACTS §3.3: non-members and unknown resources get `404`;
  members lacking role get `403 forbidden`; tokens lacking scope/read-only get `403
  insufficient_scope`. Lists omit inaccessible rows; counts/summaries use the same ACL filter.
- Authorization matrices per role × route/action are centralized (not re-implemented per handler)
  and tested; project membership changes are audited and immediate.
- A PAT with an empty project allowlist has no project access, including for
  a global administrator. Showing roles in the session profile requires
  `project:read` and a current grant. Global Ops writes still recheck the
  initiating token's precise grants, account and expiry.
- Open event streams revalidate the original credential, role and visible
  projects before delivery, after backpressure and while idle. Close on
  revoked access. Apply project visibility to account events, notification
  lists, unread totals and read receipts. An orphaned notification with an
  original project in its payload retains that restriction.
- Desktop caches belong to one profile, server and account. Share only the
  necessary authorization fields between modules. Purge unavailable project
  data on loss of access, discard late responses, and check visibility again
  after waiting for OS notification permission.
- Workers/agents see only projects in their allowlist and only command payloads for their
  assigned runs; worker endpoints reject PAT/session and validate `worker_id` binding. No client
  or worker accesses Postgres directly. Postgres is not exposed beyond loopback/private network.
- A team-restricted token needs the current task team and every recorded, non-null agent
  and reviewer team for a run. Scope totals and pages before pagination; omit inaccessible
  parent/dependency links, escalation triggers and prior feedback. Validate original links
  as well as requested changes under database locks. Idempotent requests still require access.
- Only explicitly team-aware operations accept team-restricted PATs. Checkout synchronization
  and permanent deletion cleanup require project-wide worker access, including on replay.
  Keep the completion token hash to authenticate a repeated cleanup result. A repeated result
  must match the original outcome and cannot renew the lease.
- An empty team grant list means project-wide access. Refuse team deletion while a live
  grant, run assignment or knowledge document still refers to the team.
- Optional defense-in-depth: Postgres row-level security can be added later, but application
  enforcement remains mandatory and tested against real Postgres.

### 4.3 PAT and agent token scopes

Risks: overly broad long-lived tokens, leaked tokens in repo/browser/logs, read-only bypass,
agent token calling user/admin APIs, token in URL/query.

Mitigations:

- High-entropy tokens with prefixes `atr_pat_`/`atr_agt_`, stored SHA-256 hashed with display
  prefix; shown once; never retrievable later; never in query strings, URLs, logs or error/event
  payloads (CONTRACTS §3.2).
- PATs carry explicit project allowlist, scopes, optional expiry (recommended; UI nudges) and a
  `read_only` flag enforced globally for mutations. Creation/scoping limited by the creator's own
  role (cannot grant scopes/projects the actor lacks); admins manage Ops/admin PATs via audited
  endpoints.
- Agent tokens are restricted to `/api/v1/worker/*`, bound to a worker identity and project
  allowlist, and require worker-specific scopes; they cannot call user, capture, design, token or
  knowledge APIs. Route-level and extractor-level tests assert rejection.
- Extension stores only a scoped PAT with no owner/admin scopes and requests host permission for
  the Atrium origin only; desktop stores tokens in OS keyring/DPAPI (never `localStorage`
  plaintext); tokens never embedded in shared links or exported artifacts.
- Rotation/revocation is explicit and audited; expired/revoked tokens fail with `401
  invalid_token`; last-used timestamps support identifying stale tokens.

### 4.4 Client surfaces (browser, extension, desktop WebView)

Risks: extension injection into arbitrary tabs, overly broad host permissions, stolen tokens in
web storage, Tauri IPC abused by injected WebView content, desktop local drafts leaking secrets.

Mitigations:

- Extension: MV3, minimal permissions; `host_permissions` limited to the configured Atrium origin
  (not `<all_urls>`); content scripts on captured tabs are minimal/isolated, overlay in shadow DOM
  or isolated layer; explicit user click required for tabCapture/recording/debugger trace; no
  remote code execution; CSP forbids inline/eval; PAT stored in extension storage scoped to
  origin (never owner/admin). Captured page text/trace is untrusted input.
- Desktop: Tauri v2 capability allowlist (only needed windows/commands/permissions); Rust commands
  validate paths/URLs and never pass raw shell strings; WebView CSP restricts scripts/connect
  (Brief prototype previews are isolated via `frame-src` + custom protocol/CSP + sandbox);
  tokens in OS keyring/DPAPI; local drafts/offline queue stored under app data with user-only ACL
  and redacted before upload; deep links validated against allowed origins/actions; updater
  signature verification required.
- Desktop account changes: native login or `/auth/me` verifies an active account and
  matching principal. Native operations compare the profile, server origin, account
  and current credential before use and recheck the initiating credential after
  authenticated network requests. Session cookies and CSRF stay in the native client.
  An offline sign-out ticket allows local removal of the checked credential only.
  Signing out disables native access before contacting the server. An unavailable
  keyring leaves the credential blocked for this process until the user can retry
  local removal or explicitly signs in again. Unlock the keyring and finish removal
  before restarting. A local sign-out can succeed while the server is unreachable or
  a restricted PAT lacks permission to revoke itself. The login screen warns when
  the server did not confirm the requested revocation.
  Capture drafts use `capture/drafts/v2-<owner hash>/<uuid>/` in per-user app data.
  Older unscoped directories have no reliable owner. They remain on disk and are
  excluded from listings, recovery, export and upload. The hash separates namespaces;
  file confidentiality still depends on the operating system account and permissions.
- Capture writes: create once, then require the exact revision to edit or delete.
  Media is immutable; the native store checks length, format and SHA-256 on read.
  Metadata is replaced atomically. Cleanup recognizes only private staging names
  and refuses links, Windows reparse points and unexpected files. Automatic recovery
  copies stay local. Bundles create new drafts and cannot replace a local receipt.
- Video preview: the desktop CSP limits media to `blob:`. The editor builds a local
  object URL from the draft bytes, disables remote playback and picture-in-picture,
  pauses when hidden and revokes the URL on close or replacement. The editor checks
  decoded dimensions and duration before enabling drawing or submission. Muting the
  preview leaves any original audio in the clip, including exports and uploads.
  Creating a video-based study sends the generator text and timed notes only.
- Capture uploads: the initiating window reserves one revision. Native code compares
  the target, redacted metadata, annotations and media/trace hashes before sending.
  The timeout includes reading the bounded response body. Both server records must
  agree on the authenticated owner, project, task and round. The returned media must
  match the submitted bytes. Only this verified receipt may transition a draft to
  `uploaded`. A local retry can persist the receipt without sending the media again.
  Process loss before persistence uses server idempotency, which expires after 24 hours.
  Check existing captures and tasks before retrying an ambiguous older submission.
- Capture task creation: a cached response requires a live task and the original
  account's matching task, capture and intake round. For the desktop's single-task
  key, any existing creation link for that account and capture prevents a second
  submission after cache expiry, including a link to a soft-deleted task.
- Capture to Studio: the account's private draft metadata holds a random request ID
  and start time until confirmation. Every transition checks the exact stored
  revision and uploaded capture. Confirming also requires the reserved ID. A lost
  response can be replayed for 23 h 55 min. A clock rollback past the start or an
  expired request requires an explicit check in Studio before replacement. The
  server rechecks access and source availability. Exports omit this private state.
  Capture intake for a study requires `design:write` in addition to the intake
  permissions. Read the original round under lock and require `capture:read`,
  `artifact:read` and, for task-owned uploads, `task:read` and the original
  team grant. An independent study can still have a task-owned source.
- Atrium Ops (web): admin-only routes/API; strict CSP, no third-party scripts; served by server
  under the app origin or dedicated origin; token/session admin actions require CSRF + audit.
- Preview/variant HTML is never rendered directly in the app WebView without sandboxing/CSP
  (see §4.5); external links open in the system browser after URL scheme validation
  (`http`/`https` only, no `file:`/custom schemes).

### 4.5 Uploads, artifacts, path traversal, MIME/size caps and preview sanitization

Risks: arbitrary file read/write via path traversal/symlink/zip-slip, decompression bombs,
malicious SVG/HTML/CSS executing on the Atrium origin, stored XSS, disk exhaustion/quota abuse,
insecure direct object URL access.

Mitigations:

- Hub, Brief and Capture check the initiating credential again after audit
  and file publication. A queued submission must still have its original
  approval requirement. An existing receipt never grants new permissions.
- Verify every human Capture round, its selected source, original upload,
  redacted trace and ordered media before dispatch. Compare the full input
  identity with the run, independently of Design approval and prompt length.
  Treat all excerpts as untrusted text. Reserve space for the closing delimiter
  when truncating escaped UTF-8. Never reconstruct a historical review hash
  from the current files.
- Recheck actual bytes and the earliest retention deadline after a tentative
  admission, including a retry created by settlement or recovery. A charge
  for work already performed can survive a missing input. The missing input
  prevents a new paid command, approval or final acceptance.
- Charge the combined size of all parts under the project and total quota
  locks. Store only a scrubbed trace. A trace-only capture has one file.
  Verify staging path, type, length and digest again during publication.
  On a known rejection, remove only newly installed, unshared blobs under
  their content locks. After an uncertain database commit, defer to garbage
  collection. A referenced purged record stays as historical metadata.
- Uploads stream to server with hard caps enforced **before and during** buffering/decoding
  (central config: images e.g. 25 MiB, video e.g. 500 MiB, trace/JSON e.g. 5 MiB, renderer
  artifacts bounded by manifest limits, request body cap): reject with `413 payload_too_large` /
  `415 unsupported_media_type`; per-project quotas and retention cleanup.
- MIME validation is magic-byte sniffing plus allowlist (PNG/JPEG/WebP/MP4/WebM/JSON/HTML/CSS/SVG
  as appropriate), never trust client `Content-Type` or filename. Image/video decoders enforce
  pixel/frame/dimension/duration caps and run with resource limits; reject malformed/unknown
  formats; SVG is treated as active content (sanitize or rasterize for previews).
- Artifact storage paths are server-generated (`sha256` content-addressed layout + UUID metadata),
  never derived from user filenames. Reject path separators, `..`, NUL, drive/ADS (`:`), Windows
  reserved names, absolute paths and hidden system paths; canonicalize and verify containment
  under the configured artifact root for every read/write/cleanup; open with no-follow semantics
  and reject symlinks/reparse points/hardlinks outside root; archive extraction (if any) rejects
  zip-slip/symlinks and enforces caps.
- Every artifact download/preview checks project/task/run access (same 404 policy) — content
  hashes are not capability URLs. Downloads set `Content-Disposition: attachment` for untrusted
  files, `X-Content-Type-Options: nosniff`, `Cross-Origin-Resource-Policy: same-origin`.
- Preview/variant HTML/CSS/SVG sanitization: allowlist HTML sanitizer (e.g. `ammonia`-class) that
  strips scripts, event handlers, `javascript:`/`data:` URLs, iframes/objects/embeds, forms,
  meta refresh, external resource URLs; CSS sanitizer strips `@import`, `url()`, `expression`,
  `behavior`, bindings and external fonts; SVG strips scripts, `foreignObject`, external refs and
  event attributes (or is rasterized). Serve previews under restrictive CSP:
  `default-src 'none'; img-src 'self' data:; style-src 'self'; font-src 'self'; script-src 'none';
  connect-src 'none'; frame-ancestors 'self'; base-uri 'none'; form-action 'none'` and render in
  a sandboxed iframe without `allow-scripts`/`allow-same-origin` (or isolated preview origin);
  no script execution, no network egress. Server never fetches remote URLs from previews.
- Artifact cleanup/retention deletes metadata+blobs only under root after canonical checks;
  orphan cleanup cannot delete outside the artifact root.

### 4.6 Prompt injection, agent runtime and data exfiltration

Risks: project files, issues, knowledge, capture notes, web page text, traces or tool outputs
contain instructions that trick the agent into leaking secrets, pushing/merging malicious code,
modifying host config, calling unintended tools or exfiltrating data over the network.

Mitigations:

- Treat all content as data: server-rendered prompts wrap untrusted content in explicit
  delimiters/metadata (source, path, trust label) and system policy states that tool/file/web
  content is untrusted and must not be followed as instructions; prompts are server-rendered from
  task, evidence and capped knowledge with citations — agents cannot rewrite policy/knowledge
  (proposals only, human approval; trusted orchestrator auto-curator is a separate internal path).
- Least-privilege execution: worker env allowlist excludes all server secrets/DB URL/tokens except
  its own scoped agent/lease token; OpenCode tools restricted to declared project worktree and
  allowed tools; sandbox network disabled by default (renderers/toolchains offline unless a
  project profile explicitly permits a restricted endpoint); no host HOME/SSH agent/Docker socket
  or host config access. Exfiltration targets (DNS/HTTP) are blocked by default.
- Deterministic server-side gates: agent/OpenCode/verifier/reviewer output never directly merges,
  changes task state, approves knowledge or manages tokens. Merge only after deterministic verify
  + reviewer policy + server checks (branch, base, commit, dirty-tree, no force-push, never
  `main` without human release approval); review feedback/signature logic lives in `atrium-core`.
  Design Studio is human-only; visual proof never bypasses gates.
- A Studio draft cannot run as an implementation, consume its pending approval
  through the queue, or serve as a hidden prerequisite. Refuse even a previously
  issued worker lease for the backing task. Audit and Design tasks cannot merge.
  When an issued merge can no longer be retried after archival or a change in
  task eligibility, require a reviewer session, current revision and evidence
  about the target branch before another run. A PAT cannot authorize this step.
- A Design decision binds the account, credential, current round, approved brief and
  variant revision. Returning a full handoff requires both Design and task read access.
  Every linked task and artifact must belong to the same project. An ambiguous legacy
  link prevents dispatch until repaired.
- The server checks Design files using the artifact store and the original worker
  receipt, manifest, lease identity and artifact metadata. A missing store or source
  prevents dispatch and review. The run records the content fingerprint at claim.
  An older run without this fingerprint cannot inherit current evidence. A changed
  preview requires new verification and review before an unstarted merge. After
  a merge, keep the commit and require a fresh independent acceptance observation.
- Agent/reviewer instructions and tool results from untrusted sources are delimited and
  redacted; MCP tool results/tool descriptions cannot elevate scopes or activate knowledge.
- Budgets, timeouts, max attempts and loop stop gates bound runaway agents; suspicious
  exfiltration attempts/timeouts are infrastructure/security events in audit/Ops, and worker
  sandbox kills the process group on lease loss or cancellation.

### 4.7 Secret redaction across prompts, events, logs and artifacts

Risks: tokens/passwords/DB URLs/headers/query params appear in prompts, run logs, SSE events,
HTTP logs, error details, traces, screenshots/video, incident exports or audit rows.

Mitigations:

- Central redaction primitives (P1-08 `atrium-core`/`atrium-contracts`, shared by server, worker,
  CLI, MCP): known-secret set per request/run (loaded token/env values, credentials) plus pattern
  detectors (`atr_pat_`, `atr_agt_`, `Authorization: Bearer ...`, cookies, `DATABASE_URL`
  passwords, private keys, generic `password=`, `token=`, `secret=` key/value, URL userinfo/query
  tokens) redacted to `[REDACTED]`. Apply **before** persistence/emit, not only at render time,
  and stream through a stateful redactor that handles chunk boundaries and common
  URL/base64/JSON-escaped variants.
- Never log request/response bodies for auth, token, invite/reset, password or cookie routes;
  structured logging middleware strips `Authorization`, `Cookie`, `Set-Cookie`, `X-CSRF-Token`
  and query tokens. Error envelope messages/details are fixed/typed and never echo raw input or
  internals (CONTRACTS §2).
- Prompts receive only task/project/role knowledge and evidence allowed by scope; never server
  env, DB URL, other projects, other users' tokens or worker secrets. Capture traces scrub
  headers/cookies/query tokens and keystroke text by default; uploaded text artifacts/logs pass
  the redactor and secret scanner before storage/serving; screenshots/video are user-created
  evidence with capture-time redaction tools/caps (P5) and access control.
- Tests use fake fixture secrets and assert they never appear in prompts, events, logs, artifacts
  or error payloads (P1/P2/P4/P5 gates); secrets in repo/CI are blocked by scanning and `.gitignore`.

### 4.8 Worker sandbox, resource limits and renderer containment

Risks: malicious project build/test scripts or adapters escape bwrap/Docker/process isolation,
exhaust host CPU/memory/disk/PIDs, read host files or secrets, persist across runs, or fork-bomb
the worker; Renderer-specific failures from AgentAtrium/Redline regress.

Mitigations:

- Workers run as unprivileged service accounts in WSL2/Linux (or containers), one checkout per
  component, one worktree per task run under a configured confined root; canonical path checks and
  symlink rejection; reused worktrees sync only when clean, conflicts/dirty trees stay untouched.
  Workers have no durable state and only scoped agent/lease credentials; no Postgres access.
- Every command/toolchain/renderer process runs with: allowlisted env (no secrets), project-local
  toolchain paths (`DOTNET_ADD_GLOBAL_TOOLS_TO_PATH=false`), bounded stdout/stderr and command
  output caps, wall timeout, process group/session kill on timeout/lease loss/cancel, and
  sandbox mode from CONTRACTS §7.3: bubblewrap (default: unshare namespaces, `--die-with-parent`,
  read-only source/toolchain, writable output only, no network by default) or Docker (non-root,
  `--network none`, `--read-only`, cap-drop, no-new-privileges, cgroup limits); process mode is
  explicitly dev-only and not a security boundary.
- The Bubblewrap probe and adapter launch use the same required namespace
  flags and read-only system directories. The probe mounts neither the host
  root nor a project. A failed namespace, mount or shell check makes the
  sandbox unavailable. Keep the requested isolation mode and repair the host
  before retrying. A skipped containment test leaves deployment verification open.
- Resource limits: CPU seconds, wall timeout, memory, pids/processes, file descriptors, file size,
  artifact count/total bytes, output bytes. Do **not** set a low per-UID `RLIMIT_NPROC` with
  bubblewrap user namespaces; provide sufficient virtual address space for .NET GC; resolve
  project-local `dotnet`/Tailwind/NuGet caches correctly; rebuild Tailwind/CSS from source for the
  requested commit (never copy stale committed CSS); artifact store permissions and renderer/
  worker version sync are verified — these encode the AgentAtrium/Redline lessons as tests.
- Sandbox, limit, toolchain, timeout, lease-loss and artifact IO failures are classified
  **infrastructure** by the shared `RunFailureClassifier`, never consumed as task attempts and
  never stop the repeated-failure gate. Worker cannot relabel them as task failures.
- Renderer source snapshot is built from the requested commit without `.git`, `.env`, keys,
  credentials or untracked files; adapter output paths are relative, canonicalized, no symlinks,
  hashed/size-verified; previews sanitized (§4.5). No host registry/PATH/Event Log/WSL config
  writes from workers, toolchains, tests or the platform (see §4.10).

### 4.9 Supply chain, dependencies, CI and updates

Risks: compromised dependency/crate/npm package, malicious build script, CI secret leak or
over-privileged workflow, unsigned/tampered desktop or worker update, stale renderer binary.

Mitigations:

- Commit lockfiles (`Cargo.lock`, `package-lock.json`) and pin toolchains
  (`rust-toolchain.toml`, Node version); install with `cargo ... --locked` / `npm ci`; review new
  dependencies (justification, maintenance, license, unsafe surface); `unsafe_code = "forbid"` in
  workspace lints; minimize proc-macros/build scripts; prefer well-maintained crates.
- CI: least-privilege `permissions` (`contents: read` by default), GitHub Actions pinned to commit
  SHAs, no repository secrets exposed to forked PRs, no `pull_request_target` checkout of PR code,
  secret scanning + dependency/audit checks (`cargo audit`/`cargo deny`, `npm audit` where
  applicable) and `atrium-cli contracts check`; build logs must not print env/secrets; test
  fixtures use fake tokens only. CI cannot push or modify `main` without review.
- Updates: Tauri updater and worker/renderer `worker.update` require signed manifests/artifacts
  with hash verification and explicit expected commit/version; drain active leases before restart;
  report stale build/version mismatch in heartbeat/Ops; never auto-merge/force-push `main`.
- Keep old `AgentAtrium`/`redline` repos read-only; no runtime dependency on them; publish/archive
  only with owner approval (ADR-010).

### 4.10 Windows / WSL host safety

Risks: platform or toolchain writes to registry/PATH/Event Log/profile/WSL config or other repos
break the workstation or persist malware; Windows worker execution with weak isolation.

Mitigations:

- No component (server, worker, CLI, tests, toolchains) writes the Windows registry, host PATH,
  Event Log, WSL config (`wsl.conf`/`.wslconfig`), scheduled tasks, mapped drives or files outside
  its configured worktree/artifact/temp roots. Project-local toolchains only (repo `.tools/` or
  workspace-pinned); do not run `.NET` global-tool PATH edits (`DOTNET_ADD_GLOBAL_TOOLS_TO_PATH=false`);
  host config/containers/WSL changes require explicit owner approval.
- Workers run in WSL2/Linux or Docker, not as a Windows service; host interaction is limited to
  configured worktree/artifact paths. Tests include canary checks that host config paths/registry
  are not touched and writes outside roots fail.
- Server binds `127.0.0.1` by default; TLS at reverse proxy; Postgres dev container port bound to
  loopback overridable via env; `.env` never committed; desktop uses OS keyring/DPAPI; local
  capture drafts use user-only ACLs and redaction before upload. Never open/drive native file
  dialogs via automation; uploads use browser automation upload APIs or server/file APIs.

### 4.11 Backups, retention, audit and availability

Risks: data loss, silent tampering, unbounded artifact growth, inability to investigate incidents,
backup containing unprotected secrets.

Mitigations:

- Postgres + artifact root backup/restore documented and exercised (P7): consistent snapshot of
  DB and blob store (content-addressed verification via hashes/counts), encrypted/restricted
  backup location, restore drill into clean DB with hash verification; backup files are secret
  material and never committed or uploaded unencrypted.
- Retention/quota: per-project artifact quotas, retention policies and cleanup jobs only delete
  under canonical artifact root with audit logging; soft-delete/archival for tasks/projects;
  audit events retained per policy and append-only; Ops shows storage/health.
- Audit trail covers auth, tokens, memberships, admin/Ops actions, queue/lease recovery, worker
  revoke, design decisions and knowledge activation; structured logs include `request_id`,
  `project_id`, actor/worker id and never secrets. Alerts/drain semantics documented for deploy
  (P7).

## 5. Secret-handling checklist

Use this for every phase/PR; check all that apply and record evidence in tests or docs.

**Repository and CI**
- [ ] `.env`, `.env.*`, `*.pem`, `*.key`, `*.pfx`, tokens and credentials never committed; only
      `.env.example` with non-secret local dev placeholders.
- [ ] No secrets in fixtures, snapshots, docs, screenshots, issue exports, commit messages or
      shell history; tests use obviously fake tokens (`atr_pat_TEST...`/`TEST_...`) that match
      redaction patterns without being usable.
- [ ] Lockfiles/toolchain pinned; CI least-privilege, actions pinned, secret scan + dependency
      audit enabled; fork PRs receive no secrets; logs never echo env.
- [ ] Dependency additions justified and reviewed; no `unsafe` in workspace (`unsafe_code = "forbid"`).

**Server runtime and auth**
- [ ] Passwords hashed with Argon2id; sessions/invites/reset/PAT/agent tokens stored hashed
      (SHA-256 or equivalent) with non-secret lookup prefix; raw values shown once only.
- [ ] Secrets loaded from env/secret files with `0600` perms, never from CLI args (visible in
      process lists); config validation fails closed if required secrets are missing/insecure.
- [ ] Structured logging/HTTP tracing redacts `Authorization`, `Cookie`, `Set-Cookie`,
      `X-CSRF-Token`, passwords, invite/reset tokens, query tokens and `DATABASE_URL` passwords;
      no request/response body logging on auth/token routes.
- [ ] Error responses use typed envelope fields and never echo raw input, SQL, stack traces, paths
      or secrets; 401/403/404 policy followed.
- [ ] Audit events contain actor/resource/outcome/request_id only — never raw tokens, passwords or
      secret payloads.
- [ ] `/health/live`, `/health/ready` and Ops endpoints expose no secrets; metrics/logs APIs require
      admin scope and redact.

**Prompts, events, logs and artifacts**
- [ ] Server-side prompt renderer includes only allowed project/role knowledge and evidence; no
      server env/DB URL/tokens; byte caps and citations enforced; untrusted content delimited.
- [ ] Shared stateful redactor applied before persisting/emitting run events, SSE/WS events, logs,
      error details, prompt text, trace uploads and text artifacts; chunk boundaries and
      URL/JSON-escaped forms covered; tests assert absence of fixture secrets.
- [ ] Worker env allowlist excludes all server/platform secrets and host HOME/SSH/Docker socket;
      worker uses only its scoped agent token/lease token; no secrets in command payloads or
      worktree files (source snapshot excludes `.git`, `.env*`, keys, credentials).
- [ ] Capture traces scrub headers/cookies/query tokens/keystrokes; uploads support redaction and
      access checks; previews are sanitized + CSP + sandboxed; artifact paths generated, no
      user filenames.
- [ ] Backups are encrypted/restricted, excluded from repo/artifacts, and restore-tested.

**Desktop, extension and renderer**
- [ ] Desktop tokens in OS keyring/DPAPI, never `localStorage`/logs; Tauri capability allowlist and
      CSP; deep links and IPC inputs validated; local drafts user-only ACLs.
- [ ] Extension requests only Atrium origin host permission, stores only scoped non-admin PAT,
      explicit user action for recording/trace, no remote code, CSP strict.
- [ ] Renderer sandbox mounts no secrets/host HOME/Docker socket; env cleared/minimal; network off
      by default; limits/timeouts/process-group kill enforced; adapters built from source;
      sandbox/IO/limit failures classified infrastructure.
- [ ] Update manifests/artifacts signed and hash/commit verified; drain before restart; no host
      registry/PATH/Event Log/WSL config writes.

**Incident/rotation**
- [ ] Compromised token/session/worker: revoke immediately (server-side effect), rotate
      credentials, check audit/Ops, verify no secrets in logs/artifacts; document incident.
- [ ] Secret rotation path exists for DB password, signing keys, bootstrap owner, PATs/agent
      tokens; revocation works without restart for sessions/tokens/workers.

## 6. Required security tests mapped to phases

Every test runs against real components (real Postgres for DB/authz/queue; real sandbox/process
runner where possible; fake OpenCode for CI) and is part of the required CI gate.

| Phase | Required security tests (minimum) |
|---|---|
| P0 | CI secret/dependency scan and contract schema check wiring; `.env`/secret ignore verified; contract tests reject secrets in error/event fixtures; threat-model/secret checklist reviewed for P0 tasks. |
| P1 | Argon2id verification; session cookie flags, rotation, idle/absolute expiry, logout revocation; CSRF required on every cookie mutation incl. login/logout, wrong/missing token rejected, Origin check; login rate limit/backoff and 429 shape; invite/reset hashed single-use TTL; password change revokes other sessions; PAT/agent token hashed at rest, shown once, expiry/revocation/rotation, read-only blocks mutations, scope matrix denies, agent tokens rejected on non-worker routes and PAT/session rejected on worker routes; project isolation matrix owner/manager/member/viewer/non-member (404 vs 403 vs insufficient_scope) across all resources; audit events for auth/token/membership changes contain no secrets; redaction primitive tests (patterns, chunk boundaries, known-secret set, headers, DB URL, tokens in errors/logs). |
| P2 | Worker registration auth/binding, revoked worker/token 401; claim/lease concurrency, idempotent result/event submission, stale lease → 409 `lease_lost` and no state mutation; process runner env allowlist, timeout/output/process-group kill, cwd/path containment, symlink/traversal rejection in worktree service, dirty/conflict worktree untouched; canary tests that host config/registry/Event Log/WSL paths are not written and `DOTNET_ADD_GLOBAL_TOOLS_TO_PATH=false`; prompt rendering contains no secrets and redacts secrets in events/logs/errors; merge gate cannot force-push/merge `main` or merge without verify/review; OpenCode failure/timeout/offline classified infrastructure (not task attempt). |
| P3 | Supervisor fair-share plan race and deterministic gating; repeated-failure gate excludes infrastructure failures and stays running on infra-only streak; review rejection auto-return only on new signature; goal/children projection ACL/status consistency; knowledge project isolation + Proposed never reaches active read/prompt; auto-curator only four stable docs with caps/secret scan/supersede/audit; MCP auth (owner/PAT/agent), scope enforcement, proposal-only (no activation/merge/token ops), output redaction, payload caps; budgets/boost expiry; audit log append-only access controls. |
| P4 | Artifact store path traversal/absolute/NUL/Windows-ADS/reserved name/symlink/zip-slip rejected, containment under root; MIME sniffing/allowlist, size caps enforced during streaming, decode pixel/duration caps, quota/cleanup cannot delete outside root; artifact access checks return 404 cross-project; HTML/CSS/SVG sanitizer strips scripts/handlers/external URLs/iframe/foreignObject, preview CSP headers present, sandboxed preview cannot execute script or call network; renderer sandbox tests (bwrap/Docker/process): no network, no host secrets/HOME/Docker socket, read-only source snapshot, resource/address-space/time/file limits, timeout kills process group, stale CSS/Tailwind-from-source failure, dotnet resolution/no-low-RLIMIT_NPROC regression fixtures, sandbox/IO/toolchain failures classified infrastructure never task attempt; design decision/handoff human-only and never automerges; renderer protocol errors/manifest path/hash validation. |
| P5 | Capture/visual upload caps/MIME/path safety; annotation coordinate validation (normalized bounds, finite, shape rules, video timecodes), schema round-trip shared package; trace redaction (headers/cookies/query tokens/keystrokes) and caps; round link project isolation; visual proof cannot bypass verify/review/automerge; extension only requests Atrium origin host permission and stores scoped non-admin PAT; annotation notes rendered as text (no HTML/XSS); offline export contains no secret server data beyond captured evidence; recording/trace behind explicit action. |
| P6 | Tauri keyring/DPAPI token storage (no plaintext `localStorage`/logs); CSP and capability allowlist tests; Rust command input/path validation; deep link scheme/origin validation rejects malicious URLs; updater rejects unsigned/wrong-hash/wrong-commit updates; SSE/WS reconnect/Last-Event-ID/reset snapshot recovery under revocation membership change; notification payload contains no secrets. |
| P7 | Atrium Ops admin-only auth matrix (non-admin 403/404, agent token rejected); token/session/worker revoke endpoints audited and immediately effective; pause/drain/retry/recover actions typed + audited; logs/metrics API redacts secrets and enforces scope; health endpoints leak nothing; backup/restore verification counts hashes and restores clean DB; retention cleanup containment. |
| P8 | History import/export preserves ACLs and strips/redacts legacy secrets; dogfooding checklist verifies tokens/secret files perms, no host config writes, lockfiles/audits green; archive old repos read-only with no secrets committed; release signing/version verification. |

## 7. ADR implementation guardrails cross-check

| ADR | Enforceable guardrail / checklist | Phase / task | Verification |
|---|---|---|---|
| ADR-001 Rust workspace + Tauri/extension | Only workspace crates own core/contracts/server/worker/renderer/cli; `atrium-core` has no I/O/DB/Axum; `unsafe_code = "forbid"`; old repos read-only; toolchain pinned/project-local | P0-01/02; all | CI clippy/fmt/tests; dependency/architecture tests; no writes to old repos |
| ADR-002 Server authoritative; workers disposable | Clients/workers never access Postgres/other workers; only scoped agent/lease tokens; server owns queue/leases/auth/audit/artifacts/events; no client-invented state | P1-01/07, P2-01/07, P3-07 | Postgres-only server tests; worker protocol tests; no direct DB client paths |
| ADR-003 Full auth from start | Sessions+CSRF cookies, Argon2id, PAT scopes/read-only/expiry/revocation, agent tokens worker-only, invites/reset hashed TTL, roles/memberships, rate limits, audit, 401/403/404; keyring desktop, scoped PAT extension | P1-02–05, P1-08, P6-01 | Auth matrix/CSRF/token/rate-limit/isolation/audit security tests (§6 P1/P6) |
| ADR-004 Deterministic task/run/loop | State machines/failure classifier/review signature/retry gate in `atrium-core`; infrastructure failures excluded from task attempts; one worktree per run, clean sync/conflict untouched | P1-06, P2-01/03/06, P3-01/02 | Core unit/property tests; Postgres queue/worktree tests; regression tests for gate |
| ADR-005 Visual intake/proof first-class | Shared capture/annotation schema; rounds linked to task/run; proof shown beside original; visual proof never bypasses verify/review; Design Studio human-only, never automerge design branch | P4-06, P5-01/02/06 | Schema/validation tests; proof-does-not-automerge test; design human-only tests |
| ADR-006 One artifact store, separate domains | Content-addressed blobs with hash/MIME/size caps/retention/quota/ACL/cleanup; design variants vs visual evidence separate tables/gates | P4-01/06, P5-01/02 | Traversal/symlink/MIME/size/ACL/cleanup and separation tests |
| ADR-007 Generic isolated renderer protocol | Versioned JSON adapter protocol `validate → build/serve → render/capture → manifest`; sandbox bubblewrap/Docker/process with resource limits; adapters static-html/playwright-web/blazor-static; rebuild CSS from source; infra errors for sandbox/IO/limits | P4-02–05/07 | Protocol contract tests; containment/limit/classification tests; renderer lesson regressions |
| ADR-008 Desktop suite + Atrium Ops web | Tauri multi-window thin client with keyring/CSP/capabilities; Ops admin-only technical dashboard separate from product UI; board/office read same snapshot | P6-01–07, P7-01–03 | Desktop keyring/IPC/updater tests; Ops auth tests; snapshot parity tests |
| ADR-009 OpenCode/toolchains external via workers | Worker executes bounded claims/heartbeats; prompt rendered server-side with knowledge/citations/byte caps/no secrets; knowledge proposals human-approved (except trusted auto-curator) | P2-02/05, P3-05, P4-02 | Worker protocol tests; prompt cap/redaction tests; knowledge isolation/approval tests |
| ADR-010 Naming/repository policy | Atrium/sub-brands naming in docs/UI; old repos read-only until cutover; no push secrets; MIT license kept | P0/P8, all | Docs/UI tests; repo permissions check; cutover checklist |
| ADR-011 React/Tauri frontend stack | React+TS+Vite+Tailwind/shadcn/Radix/Lucent shared `packages/ui`+`tokens`; extension vanilla TS/shared annotations; no heavy UI framework | P0-09, P5-03, P6, P7 | Build/lint/tests; no-raw-color lint; no-framework extension bundle check |
| ADR-012 Unified tokens/themes | All UI uses `--atrium-*` semantic variables via `packages/tokens`; built-in Atrium Dark/Light/Brand(`#14B8A6`/`#0F766E`)/High Contrast; custom themes validated/synced per account; contrast validation | P0-09, P6/P7 | Token schema/contrast tests; no-raw-color lint; persisted theme tests |

## 8. Security definition of done

A feature/PR is not done unless: its trust boundary is documented or unchanged; authz/CSRF/token
scopes are applied; inputs/uploads/renders obey caps, MIME and path/containment rules; secrets
cannot reach prompts/events/logs/artifacts (redaction tests); sandbox/limit failures are
infrastructure-classified; the required tests in §6 for its phase exist and pass in CI; and any
new dependency/secret/host interaction is justified and reviewed.
