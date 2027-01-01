# Atrium v2 — Wire Contracts & Protocol Conventions

Status: P0-05 baseline. Normative for all server APIs, realtime streams, worker/agent tokens,
renderer adapters, capture/annotation payloads and MCP tools unless superseded by a new ADR or a
versioned protocol bump.

Source of truth for types: `crates/atrium-contracts` (shared by `atrium-server`, `atrium-worker`,
`atrium-renderer`, `atrium-cli`, and Tauri desktop). Pure domain rules stay in `crates/atrium-core`.
Clients (React/Tauri, MV3 extension, CLI, MCP) consume exported OpenAPI/JSON Schema, not ad-hoc
TypeScript types.

## 1. Common conventions

### 1.1 IDs

- All durable entity IDs are **UUIDv7**, generated **server-side** (clients may generate temporary
  local draft IDs in UUIDv7 format, which the server replaces on first upload).
- Wire format: canonical lowercase hyphenated 36-character string, e.g.
  `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01`. Never expose database integers or sequential IDs.
- JSON field names end in `_id` (`task_id`, `project_id`, `run_id`, `artifact_id`, `worker_id`).
  Absent/nullable `*_id` means "not linked yet"; nullable foreign keys are explicit in schema.
- Content-addressed blobs use `sha256:<64 lowercase hex>` for their content hash and a UUIDv7
  `artifact_id` for the metadata row. Hash alone is never an authorization token; access is always
  checked against the owning project.
- IDs are opaque strings to clients: never parse, sort by, or infer ordering/count from them.
  Time-ordering guarantees come from timestamps and stream `seq`, not UUIDv7 byte layout.
- Credentials (see §3.2) have their own display prefixes (`atr_pat_`, `atr_agt_`) and are never
  entity IDs.

### 1.2 Timestamps and durations

- All timestamps are UTC **RFC 3339** with millisecond precision and a `Z` suffix:
  `2026-12-15T12:34:56.789Z`. No local offsets, no unix seconds/floats on the wire.
- Database columns are `timestamptz`; domain code uses UTC only. Calendar dates (e.g. daily budget
  bucket, `YYYY-MM-DD`) are explicit `*_date` fields in UTC and are not timestamps.
- Durations use integer milliseconds with `_ms` suffix (`timeout_ms`, `lease_ttl_ms`,
  `retry_after_ms`); video annotation timecodes are integer milliseconds from media start.
- Server responses that clients schedule against include `server_time` (RFC 3339) so clock skew
  can be measured; lease/heartbeat decisions are always made by the server clock.
- `created_at` and `updated_at` are present on mutable resources; append-only rows
  (`RunEvent`, `AuditEvent`, submitted visual rounds) may have `created_at` only.

### 1.3 Naming, casing and wire encoding

- JSON is UTF-8. JSON keys, query parameters, enum values and typed error codes are
  **`snake_case`** / lowercase (`validation_failed`, `design.render` command kind use the literal
  registered names where explicitly stated). Rust fields are `snake_case`; TypeScript local code
  is `camelCase` but generated/wire DTOs keep `snake_case` unchanged.
- Rust enums serialize as lowercase `snake_case`; command kinds keep their registered dotted names
  (`"opencode"`, `"command"`, `"git"`, `"design.render"`, `"design.generate"`, `"worker.update"`).
- Event `type` values are `<entity>.<past_tense_verb>` in lowercase (`task.updated`,
  `run.finished`, `capture.created`). Media MIME types are lowercase IANA strings.
- HTTP route paths are plural, kebab-case nouns under `/api/v1` (`/projects/{project_id}/tasks`,
  `/workers/{worker_id}/leases`). Path parameters are `{snake_case}`. Headers follow HTTP
  conventions (`Authorization`, `Idempotency-Key`, `X-Request-Id`, `Last-Event-ID`).
- Environment variables are `SCREAMING_SNAKE_CASE` prefixed `ATRIUM_` (except established
  `DATABASE_URL`, `RUST_LOG`); database tables/columns are `snake_case`; crates are `atrium-*`.
- JSON numbers: entity revisions and byte counts are integers; normalized coordinates are finite
  JSON numbers (no `NaN`/`Infinity`); monetary cost uses integer micro-units (e.g. `cost_micros`)
  to avoid float money. Unknown request fields are rejected (`deny_unknown_fields`) on strict
  command/config DTOs; clients must ignore unknown response/event fields.
- Optional fields are omitted when absent in responses unless absence is meaningful and documented
  (then `null` is explicit). PATCH requests change only present fields; nullable fields may be
  cleared with explicit `null`.

### 1.4 Pagination, filtering, sorting and concurrency

- Collection endpoints are cursor-paginated: query `limit` (default 50, max 200) and opaque
  `cursor`. Response envelope:

```json
{
  "items": [],
  "next_cursor": "eyJ2IjoxLCJjcmVhdGVkX2F0IjoiLi4uIiwiaWQiOiIuLi4ifQ",
  "has_more": false
}
```

- Cursors are base64url-encoded, versioned keyset positions (`(created_at, id)`) and opaque to
  clients. A cursor is bound to the endpoint, filter and sort; reusing it with different filters
  returns `400 invalid_cursor`. `next_cursor` is present iff `has_more` is true.
- Captures, rounds, comments and notifications use the original database
  timestamp in microseconds for this position. The timestamp displayed on a
  list item can have lower precision. The desktop rejects a project page
  that advertises more results with a missing or previously issued cursor.
- No offset pagination on mutable collections. Counts for boards/child goals are returned by
  dedicated summary endpoints or `include_counts=true` where documented, never by scanning pages
  client-side. Tab counts must match the same snapshot query that produces the cards.
- Filters are explicit `snake_case` query parameters. Multi-value filters repeat the parameter
  (`status=ready&status=running`); booleans are literal `true`/`false`; time ranges use
  `<field>_after` / `<field>_before` (inclusive-exclusive: `>=` / `<`); text search uses `q`
  (trimmed, max 200 chars, case-insensitive, no query syntax). Unknown query params return
  `400 malformed_request` unless explicitly allowed.
- Default sort is newest-first `created_at:desc`. Where sorting is configurable, `sort` accepts
  an allowlisted `field:asc|desc` only; unknown fields return `400 malformed_request`.
- Mutations that can race accept optimistic concurrency: the resource has an integer `revision`,
  responses carry `ETag: W/"<revision>"`, and conditional mutations send `If-Match: W/"<revision>"`
  (or `expected_revision` where documented). Stale revision returns `409 revision_conflict` with
  current revision in `details.revision`.
- If both conditions are supplied, **each** must match the locked revision.
  The desktop sends `If-Match` on task deletion. Permanent deletion also
  requires the original title and project write authority for the operation.
  A client may retry `active_run` after work ends; `revision_conflict`
  requires a fresh snapshot and a new confirmation.
- Project revisions start at 1 and advance on each persisted project update.
  Use the displayed project revision for edits, archive, restore and permanent
  deletion, and `If-Match` for soft deletion. When deleting the last active
  project, select an eligible archived `replacement_project_id` and send its
  `expected_replacement_revision`. The caller needs management access to both.
  Omit both fields if another active project exists. A retry of a permanent
  deletion checks the original confirmed revisions, including the replacement's
  revision **before** activation. Receipts predating these checks cannot prove
  a revision they did not store.
- Routes supporting retries accept an `Idempotency-Key` header (UUIDv7 recommended); the
  server caches the first response for 24 h per actor+route+key and returns it verbatim on replay
  (with `X-Atrium-Idempotent-Replay: true`). Same key with a different request body returns
  `409 idempotency_conflict`. Studio creation is a resource replay (see below); worker command
  results and uploads have their own idempotency rules (§6.3, §7).
- `POST /api/v1/projects/{project_id}/tasks` (200 `TaskView`) and `/intake`
  (201 `GoalIntakeResponse`) accept one optional key, 1–200 visible ASCII characters
  excluding commas. The receipt is scoped to the account, project and operation.
  The server hashes the key and the full parsed request, including the target team,
  role and ordered attachments. It stores a compact receipt in the same transaction
  as the task, files and queue changes. The receipt omits message text, attachment
  names and bytes. A new request without a key or after 24 hours can create new work.
- To check a lost response use **POST** to `/tasks/replay` or `/intake/replay`
  under the same project with the original key and JSON. These paths only look up
  a receipt. A missing or malformed key returns 422, an absent or expired receipt
  returns 404, and a different valid request under a live key returns
  `409 idempotency_conflict`. A match returns the original status, body and ETag
  with `X-Atrium-Idempotent-Replay: true`, including after approval or edits.
  Refresh the board for the current revision. A missing receipt cannot establish
  whether an earlier submission succeeded.
- Both paths require session plus CSRF or a writable PAT with `task:write`
  (also `task:queue` for intake). A team-scoped PAT must supply an allowed `team_id`;
  other callers can omit it to use the project default. Before replay, verify
  current grants, the original task and team, parent and dependency access, the
  retained attachment bytes and the reconstructed response hash. Unavailable
  evidence blocks replay. Desktop keeps the request in the open dialog for up to
  23 hours and uses only the lookup path to check an uncertain result.
- JSON request bodies for task creation, `/tasks/replay` and `PATCH /tasks/{task_id}`
  have a **640 KiB** ceiling. `/intake` and `/intake/replay` accept **16 MiB**,
  including Base64 attachments. These are byte limits on the encoded request.
  Exceeding one returns 413; field lengths and attachment limits still apply.
  See `requestBody.x-atrium-max-bytes` in [OpenAPI](api/openapi.json).
- New submissions resolve an explicit custom `role_key` against active roles
  for the selected or default team, then shared project roles. An unavailable,
  disabled or unrelated custom role returns `422 validation_failed`, path
  `/role_key`, code `invalid_reference`, before attachment staging. Implicit
  selection and built-in role fallbacks remain available. Checking an existing
  receipt precedes this validation: retiring a role does not rewrite history.
- The project team directory requires `project:read` for PATs. Board accepts
  `project:read` or `task:read`; metrics accepts `project:read` or `run:read`.
  A `team_id` narrows these reads within the current grants. For restricted
  PATs, metrics requires an explicit permitted team. Never reuse pagination
  cursors after a team change.
- `POST /api/v1/captures/{capture_id}/task` accepts the single-task key
  `desktop-task:<capture_id>`. Within the cache window the server verifies the
  original task and intake round and resolves the exact link, including on older
  cached responses. A missing link or deleted task returns `404`. On a cache miss
  the presence of a `created_task` link for that capture and account returns
  `409 idempotency_conflict`. Check the project before taking further action.
  Attachments, other authors and independently keyed requests keep their usual semantics.
- MV3 uses `extension-task:<capture_id>` for both `/task` and `/attach` on
  that capture. The request fingerprint includes the public PAT ID. Once a
  link exists for this account, the other route, another token, different
  input or a cache miss after expiry returns `409 idempotency_conflict`.
  An exact retry during the receipt window must resolve the same link.
  Keep the original upload `round_id` and the linked `task_round_id` separately.
  Both writes require `capture:write` and `task:write`; the panel also needs
  `task:read` to select an existing task. The extension creates `visual_task`
  in Backlog. Replaying a queued capture never starts a task request.

## 2. REST error envelope and typed codes

Every non-2xx API response has `Content-Type: application/json` and this envelope (no partial
success mixed with errors; batch endpoints return per-item results inside a 2xx response):

```json
{
  "error": {
    "code": "validation_failed",
    "message": "Request validation failed.",
    "request_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01",
    "retryable": false,
    "details": {
      "issues": [
        {
          "location": "body",
          "path": "/title",
          "code": "too_long",
          "message": "Must be at most 200 characters."
        }
      ]
    }
  }
}
```

- `code` is a stable, typed machine code from the registry in `atrium-contracts::errors`; clients
  branch on `code`, never on `message`. New codes may be added additively in v1; clients must fall
  back to the HTTP status for unknown codes. `message` is a short human-readable English string
  (UI localizes by code), must not contain secrets, stack traces, SQL or filesystem paths.
- `request_id` matches the `X-Request-Id` response header (generated UUIDv7 if the client did not
  supply one). It is the correlation key for server logs and audit events.
- `retryable` is advisory; `429` and `503` also set `Retry-After` and `details.retry_after_ms`.
- `details` is optional; shape depends on `code`. Never leak whether a project/secret exists in a
  message when the policy says `404`.

| Code | HTTP | Meaning |
|---|---|---|
| `malformed_request` | 400 | Invalid JSON, unknown field/query param, bad header/body shape |
| `validation_failed` | 422 | Well-formed request failed domain/field validation (`details.issues`) |
| `invalid_cursor` | 400 | Cursor malformed or reused with different filters/sort |
| `not_found` | 404 | Resource does not exist or actor has no access to its project |
| `auth_required` | 401 | No credentials supplied for a protected route |
| `invalid_credentials` | 401 | Wrong email/password on login |
| `session_expired` | 401 | Session missing, expired, rotated or revoked |
| `invalid_token` | 401 | PAT/agent token malformed, unknown, expired, revoked or wrong type |
| `csrf_failed` | 403 | Missing/mismatched CSRF token or disallowed Origin on cookie mutation |
| `forbidden` | 403 | Authenticated actor lacks role/action permission on an accessible project |
| `insufficient_scope` | 403 | Token lacks required scope, is read-only, or token type is not allowed here |
| `revision_conflict` | 409 | `If-Match`/`expected_revision` failed |
| `idempotency_conflict` | 409 | Idempotency key reused with a different payload |
| `lease_lost` | 409 | Worker lease expired, was revoked, or command was reassigned |
| `conflict` | 409 | Domain state conflict (duplicate name, invalid transition race, etc.) |
| `payload_too_large` | 413 | Body/upload exceeds cap (`details.max_bytes`) |
| `unsupported_media_type` | 415 | MIME/type not accepted for this endpoint |
| `rate_limited` | 429 | Per-actor/IP/route limit exceeded |
| `protocol_unsupported` | 400 / 426 | Worker/renderer protocol version not supported |
| `internal_error` | 500 | Unexpected server failure (no internal detail) |
| `dependency_unavailable` | 503 | Postgres/artifact store degraded; safe to retry later |

### 2.1 Validation error shape

`validation_failed` (422) and `malformed_request` (400) put issues in `details.issues`, sorted
deterministically by `(location, path, code)`:

```json
{
  "issues": [
    { "location": "body", "path": "/variants/0/viewport/width", "code": "out_of_range", "message": "Must be between 240 and 7680." },
    { "location": "query", "path": "/limit", "code": "out_of_range", "message": "Must be between 1 and 200." }
  ]
}
```

- `location`: `body` | `query` | `path` | `header`.
- `path`: RFC 6901 JSON Pointer relative to that location (`""` for the root). Array indices are
  decimal. Issues point at the smallest useful field; unknown body fields report their path.
- `code` is a short validator code (`required`, `invalid_format`, `too_long`, `out_of_range`,
  `invalid_enum`, `invalid_coordinate`, `unknown_field`, ...). `message` may be shown in dev
  tooling; product UI maps `(code, path)` to localized copy.

## 3. Authentication & authorization conventions

### 3.1 Browser and desktop webview sessions (cookie + CSRF)

- Session cookie: `atrium_session=<opaque>`; attributes `HttpOnly; Secure; SameSite=Lax;
  Path=/`; host-only for the API origin (no `Domain` wildcard). Dev on loopback may omit `Secure`
  only when `ATRIUM_DEV_INSECURE_COOKIES=1` is explicit in local config.
- Sessions are opaque 256-bit random values stored **hashed** (SHA-256) in Postgres with expiry,
  idle timeout, `last_seen_at`, user agent/IP hash (for audit) and revocation flag. Session ID
  rotates on login, privilege change and password change; logout deletes server-side.
- CSRF: double-submit synchronizer. A non-`HttpOnly` `atrium_csrf` cookie (same `SameSite=Lax`,
  `Secure`, random 256-bit) and the `X-CSRF-Token` request header must both match a value bound to
  the session. Every unsafe method (`POST`, `PUT`, `PATCH`, `DELETE`) authenticated by cookie must
  present it; `Origin`/`Sec-Fetch-Site` are validated against the configured app origins. CSRF is
  required on login and logout too (unauthenticated login uses a pre-session CSRF cookie issued by
  `GET /api/v1/auth/session`). Failure is `403 csrf_failed`.
- Session endpoints: `GET /api/v1/auth/session` (current user, CSRF token, available projects),
  `POST /api/v1/auth/login`, `POST /api/v1/auth/logout`, `POST /api/v1/auth/password/change`,
  invite/reset acceptance endpoints with one-time hashed tokens and TTL.
- No token in URLs or query strings. Cookies are never accepted on `/api/v1/worker/*` or `/mcp`.

### 3.2 Personal access tokens (PAT) and agent tokens (Bearer)

- Header: `Authorization: Bearer <token>`. Never cookies, query params, URL fragments or logs.
- Prefixes: PAT `atr_pat_<43 base62/url-safe chars>`; agent/worker token `atr_agt_<43 chars>`.
  At least 256 bits of CSPRNG entropy. Tokens are shown **once** at creation/rotation; the server
  stores only a SHA-256 hash plus a non-secret lookup prefix/fingerprint for display and revocation.
- PAT attributes: owner account, name, `scopes`, `project_ids` allowlist (empty = no projects,
  never implicit all-projects unless scope is explicitly global/admin), `read_only` flag,
  `expires_at` (optional but required for invite/reset; recommended for PATs), `last_used_at`,
  `revoked_at`. A read-only PAT is rejected for any mutating route even if write scopes are set.
  Rotation issues a new token and revokes the old atomically (short overlap optional, audited).
- Agent tokens are machine identities bound to a worker registration/agent instance, allowed only
  on `/api/v1/worker/*` routes for their bound `worker_id` and project allowlist. They cannot call
  user/product APIs, upload captures, manage tokens or read knowledge except via worker command
  payloads. A valid agent token on a non-worker route returns `403 insufficient_scope`; worker
  routes reject PAT/session credentials.
- Scope grammar: `<resource>:<action>` (or `<resource>:*`), evaluated server-side per route and
  resource. Baseline registry:

| Domain | Scopes |
|---|---|
| Projects/tasks | `project:read`, `project:write`, `task:read`, `task:write`, `task:queue`, `task:review` |
| Goal verification | `acceptance:verify` only; no wildcard or additional scopes |
| Runs/evidence | `run:read`, `run:write`, `run:cancel`, `artifact:read`, `artifact:write` |
| Knowledge | `knowledge:read`, `knowledge:propose` |
| Design | `design:read`, `design:write`, `design:decide` |
| Capture/visual | `capture:read`, `capture:write` |
| Project environments | `environment:read`, `environment:deploy`, `environment:manage`; `environment:approve` never grants production operations to a token |
| Operations | `ops:read`, `ops:admin`, `token:manage`, `audit:read` |
| Worker | `worker:register`, `worker:claim`, `worker:execute`, `worker:event`, `worker:update` |

- Roles (owner/admin/manager/member/viewer/tester) and token scopes are both enforced: a request
  must pass role permission **and** token scope/project allowlist **and** read-only check. Global
  admin endpoints require a session or a PAT with explicit `ops:admin` (never agent token).
- An interactive owner can issue and rotate a dedicated writable verifier PAT for one project.
  It reads the pending verification queue without task text and posts measured observations.
  See [goal acceptance](runbooks/goal-acceptance.md) for the probe protocol and recheck policy.
- Extension stores only an origin-scoped PAT without owner/admin scopes and requests host
  permission for the Atrium origin only. Desktop stores session/PAT in OS keyring/DPAPI, never
  `localStorage`. See `docs/SECURITY.md`.

### 3.3 401 / 403 / 404 policy

Apply in order: authenticate -> authorize project membership -> authorize token scope ->
authorize action/role.

- **401** when credentials are missing, malformed, expired or revoked (`auth_required`,
  `invalid_token`, `session_expired`). Bearer failures include
  `WWW-Authenticate: Bearer realm="atrium", error="invalid_token"` (no detail on why).
- **404 `not_found`** when the resource does not exist **or** the actor is not a member of the
  owning project (including private project IDs, tasks, runs, artifacts, captures, design
  studies, knowledge docs). This prevents cross-project existence enumeration. Query results
  simply omit inaccessible rows.
- **403 `forbidden`** when the actor is a member of the project (or a global admin acting on an
  existing project) but lacks the role permission for the action.
- **403 `insufficient_scope`** when the actor has project access but the PAT/agent token lacks the
  scope, is read-only, or is a disallowed token type for the route. Do not reveal resource fields
  in the error.
- **403 `csrf_failed`** for cookie mutations after auth succeeds; missing auth still yields 401.
- **429 `rate_limited`** with `Retry-After` on login, token use, uploads, MCP and other sensitive
  endpoints; limits are keyed by account/token/IP and are audited on repeated trips.
- Unknown routes under `/api` return the same error envelope (404), never HTML.

### 3.4 Environment actions and candidate revisions

Environment routes are project-wide. A PAT needs a matching project grant, no team
restriction and the route scope. Reads also accept `project:read`. A production approval,
refresh, cancellation or rollback requires a manager, global admin or owner using an
interactive session with CSRF. Configuring push observation requires the owner's session.
The server checks the original credential, account, grants and project policy again before
committing a change or recording an external dispatch.

`PATCH` and `DELETE /api/v1/projects/{project_id}/environments/{environment_id}` accept
`expected_revision` (body for PATCH, query for DELETE) and a single `If-Match` header.
If both are present, both must match the locked row. A stale revision yields
`409 revision_conflict`; repeated headers or a list of tags are malformed. Use a positive
integer up to `9223372036854775807`. PATCH returns the saved environment and its revision
from the write transaction. DELETE returns `204 No Content` only when there is no deployment
history, pending alpha work or unresolved dispatch claim. A conflict leaves the destination
and its evidence intact.

The verified `current_deployment` and `current_deployment_id` are present together.
`last_deployment` is history and may be newer than the live deployment. A successful
checkout response reports the synchronization outcome. It gives no assurance that
automatic alpha deployment has started or that the provider has confirmed the build.

- `pending_alpha` means an automatic checkout is waiting for delivery. This includes the
  first item between checkout commit and dispatch. A manual trigger or rollback cannot
  overtake the queue on an active, unprotected automatic alpha.
- `unresolved_dispatch` means the server recorded a provider request but cannot match it
  to a saved outcome. Check provider history before attempting recovery.
- Older responses can omit both flags. Clients default them to `false` and the server
  enforces both conditions again on deletion.

The worker's checkout result retains the original SHA spelling and optional ref for replay.
The effective job uses a lowercase SHA and the full branch ref. Replay, PR polling and
delivery require the original request and applicable audit transitions. For an observed
push, `deployment_commit` identifies the verified remote build; the acceptance plan retains
its local `build_commit` and required revisions. A busy proof returns `409 conflict` on
the report route, with no report or acceptance written.

On `POST /api/v1/worker/checkout-sync/{job_id}/result`, a temporary database lock yields
`409 conflict`, `error.retryable: true` and a positive `error.details.retry_after_ms`.
The worker can resubmit that same report while the original lease remains valid. It
must stop on cancellation, expiry, `lease_lost`, an idempotency conflict or a permanent
conflict. A retry of the report does not authorize another Git operation.

The claim and result routes require a registered worker with a project-wide
`worker:execute` grant. The authenticated token must still be valid under its
original digest. A claim returns `204` when no eligible project remains. If
access disappears while the request waits for the job, a result or replay
returns `404` without job details. Expiry of a running lease returns `409
lease_lost` while the reporting token is still valid. A matching terminal
receipt can be read after lease expiry with current authorization.

`lease_expires_at` cannot exceed the issuing token's expiry. The server checks
the reporting token and the running lease before further Gitea requests and
after writing the result and audit. Expiry aborts the local transition.
Check the remote ref and PR before retrying an interrupted operation.

Workers reporting `draining`, `updating` or `offline` receive no new checkout.
The last heartbeat must exist and remain within the configured interval through
claim publication. A worker can finish its current lease after a heartbeat gap
or during a drain with valid credentials. Revocation blocks delivery immediately.
Its response counts an outstanding Git lease until the lease ends.

In Ops, worker `active_leases` includes unexpired commands and Git checkouts.
Worker `used_slots` and queue `health.active_leases` count only commands.
The deployment drain also counts active push observations.

A signed update in `requested`, `verified`, `draining` or `installed` makes
registration and heartbeat return `desired_state: update`. The worker receives
no new commands or checkouts. `POST /api/v1/worker/update-jobs/claim` returns
`204` without incrementing the delivery attempt while a command or checkout
lease is live. A state report for a job never delivered to the worker returns
`409 conflict`. Installation requires `drained: true` and no live leases.
Both dispatch and state reports require the original request token to retain
`worker:update` through commit. `failed` and `restarted` end the restriction.

`POST /api/v1/ops/drain/start` stops new checkout leases, PR reconciliation,
automatic alpha dispatch, provider status checks and push observation claims.
The project loop's `draining` state applies the same restrictions to that project.
Authorized work already in progress may finish. Pending delivery keeps its order.
`GET /api/v1/ops/drain` and `POST /api/v1/ops/drain/wait` report live command,
checkout and push observation leases in `active_leases` and distinct projects
in `active_projects`. An automatic provider transaction can still be writing
when both counts are zero. Require `active: true`, `drained: true` and
`timed_out: false` before proceeding with maintenance.
Ops sends `If-Match: W/"<revision>"` with the revision shown when the operator
opened the confirmation. On `409 revision_conflict` reload the window and
require a new decision. A delayed response belongs to its original window.

The server records `checkout.sync_claimed` in the audit with the worker, attempt,
limit and fingerprints of the request, progress and result. The audit contains no
lease credential. A checkout retry needs a matching `checkout.sync_retry_scheduled`
transition. A protected merge instead advances to a separate verification phase.
If the server closes a lease during recovery, a late result returns
`409 lease_lost`. A changed lease history requires operator review and cannot
grant another attempt.

`POST /api/v1/projects/{project_id}/environment-candidates` accepts two optional preconditions:

| Field | Meaning |
|---|---|
| `expected_task_revisions` | One positive revision per `task_ids` entry, in the same order as the request. |
| `expected_revision` | Positive revision of the explicitly selected beta `environment_id`. |

Malformed preconditions return `422 validation_failed`. A stale selection returns
`409 revision_conflict`. The server records its own initial revisions for older clients.
It releases the database connection during composition and checks the selection, destination,
source commits, review evidence, provider grants and caller again before freezing. A busy
input or a change to the proof returns a conflict. The caller must reload the affected data.

Revisions describe what the user saw. The composition request digest still identifies the
project, environment, name, baseline and ordered task sources. The stored manifest includes
`verification.environment_revision` and `verification.tasks[].task_revision` for new freezes.
Replaying the same composition preserves the original evidence. A historical candidate
without sufficient evidence can appear in the list with `manifest.verified: false`.

Promotion, production approval and rollback accept `expected_revision` for the destination.
Successful idempotent retries return `x-atrium-idempotent-replay: true` and the original
deployment after checking its evidence and current caller. A mismatched explicit key returns
`409 idempotency_conflict`. See the [environment runbook](runbooks/environments.md)
for terminal retries, independent approval records and provider confirmation.

On a production request, `approval_count` counts distinct recorded human votes against
the frozen `required_approvals` (1–10). An open vote is `queued` with `approval_pending`
and fewer votes than required. A terminal cancellation ends voting. A client must
reload after an uncertain response and verify the current request, its timeline and
the selected target before authorizing another action.

## 4. Realtime event envelope (SSE / WebSocket)

### 4.1 Envelope

All realtime event types are versioned DTOs in `atrium-contracts::events`:

```json
{
  "id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01",
  "seq": 1042,
  "stream_id": "project:0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00",
  "type": "task.updated",
  "version": 1,
  "project_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00",
  "occurred_at": "2026-12-15T12:34:56.789Z",
  "actor": { "kind": "user", "id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02" },
  "resource": { "kind": "task", "id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03", "revision": 7 },
  "payload": { "status": "running", "priority": "high" }
}
```

- Required: `id` (UUIDv7 event id), `seq` (unsigned integer, strictly increasing per stream),
  `stream_id`, `type`, `version` (event type version, starts at 1), `project_id` (nullable only on
  account/global streams), `occurred_at`, `actor` (`user`/`agent`/`worker`/`system` with id),
  `payload`. `resource` is present when the event concerns one entity; `payload` carries the
  event-specific fields (mutation events include the changed fields and resulting `revision`).
- Event rows are written in the same Postgres transaction as the domain mutation (transactional
  outbox/stream table) so persisted state and events cannot diverge. Delivery is at-least-once;
  clients must apply events idempotently (keyed by `id`/`resource.revision`) and may refetch the
  resource on gaps or conflicts.
- Event types are additive within a `version`: new optional payload fields and new event types do
  not bump existing versions. Removing/renaming/retyping a payload field requires a new `version`
  (or new type). Consumers ignore unknown fields and unknown event types. Closed vs open enums:
  events carry open enums so new states do not break old clients; unknown values are displayed
  via a generic fallback.
- Payloads never include secrets, auth headers, raw token values, full prompts containing
  redacted data, or unbounded logs. Large outputs are artifacts/`RunEvent` refs; realtime events
  carry bounded summaries and IDs.
- Streams: project stream `GET /api/v1/projects/{project_id}/events` (requires project
  membership; `project_id` always set), account stream `GET /api/v1/me/events` (notifications,
  invites, loop alerts; `project_id` may be null), and optional run stream
  `GET /api/v1/runs/{run_id}/events` for a single run. Access is re-checked on connect and when
  a membership/token revocation closes the stream.
- `project.created`, `project.updated`, `project.archived`, `project.restored`,
  `project.deleted` and `project.permanently_deleted` carry the resulting
  project revision on the resource and a status or changed field names.
  A replacement project receives its own `project.restored` event. Task
  removal uses `task.deleted` or `task.permanently_deleted`. Fetch a complete
  resource when an event omits changed values or skips a resource revision.
- `capture.evidence_missing` and `capture.evidence_restored` carry
  `{task_id, missing}`. Refresh the task and waiting summary. A task may
  contribute to both `capture_waiting_count` and `design_waiting_count`.
  The two counts describe independent reasons and can overlap.

### 4.2 SSE wire format and resume

- SSE response: `Content-Type: text/event-stream; charset=utf-8`, `Cache-Control: no-cache`,
  `X-Accel-Buffering: no`. Each event is `id: <seq>\nevent: <type>\ndata: <envelope JSON>\n\n`.
  Comments (`: keepalive`) every 15 s; server sends `retry: 3000` on connect.
- Client reconnect sends `Last-Event-ID: <last seq>` (or `?last_event_id=<seq>` only for
  EventSource fallback; no credentials in query). Server replays events with `seq > last` from the
  retained stream window (bounded ring/outbox; minimum 5 minutes / 1000 events per stream).
- If the cursor is older than the retained window, or after server restart/data reset, the server
  first emits a `stream.reset` event for that stream (`seq` = current head, payload
  `{ "reason": "cursor_expired" | "stream_reset", "snapshot_required": true }`) and then continues
  with live events. On `stream.reset` or a 409/410 reconnect, refetch
  authoritative snapshots and resume from the new `seq`. Filtering a global
  sequence by access or project can leave valid gaps between events.
- Snapshot recovery: every resource/list is always fetchable via REST and includes `revision`
  (and the stream head `seq` in response header `X-Atrium-Stream-Seq` where relevant). Standard
  client algorithm: fetch snapshot (store `as_of_seq`), open SSE with `Last-Event-ID: as_of_seq`,
  buffer live events until snapshot applies, drop events with `seq <= as_of_seq`, refetch on
  reset or a resource revision gap. TanStack Query caches are updated from events but REST remains authoritative.
- Browser `EventSource` may use cookie auth on the same origin (GET is safe; no CSRF needed).
  Desktop/extension/clients needing Bearer headers use streaming `fetch` or WebSocket; tokens
  never go in SSE URLs.

### 4.3 WebSocket option

- `GET /api/v1/ws` (upgrade) is an optional transport carrying the identical JSON envelope. Auth
  uses the same cookie+Origin check at upgrade or `Authorization: Bearer`; worker/agent tokens are
  not accepted. Inbound frames are JSON `{ "type": "subscribe", "stream_id": "...",
  "last_seq": 0 }`, `{ "type": "unsubscribe", ... }`, `{ "type": "ping" }`; server replies
  `pong` and event frames. Missing/expired lease-like subscriptions close with a typed close
  code; reconnect/replay semantics are identical to SSE (`last_seq` plays the role of
  `Last-Event-ID`). SSE is the required v1 transport; WS must not invent different semantics.

## 5. OpenAPI / JSON Schema export and compatibility

### 5.1 Generation and artifacts

- The Rust DTOs and enums in `crates/atrium-contracts` use `serde` and `schemars::JsonSchema`.
  The crate exports OpenAPI 3.1 and the protocol schemas locally, without a running server or token.
- `cargo run --locked -p atrium-contracts --example export_contracts` writes:
  - `docs/api/openapi.json` — HTTP API, auth schemes, error envelope and REST DTOs.
  - `docs/api/errors.schema.json` — error envelope and validation issues.
  - `docs/api/events.schema.json` — event envelope + event type payloads/versions.
  - `docs/api/worker-protocol.v1.schema.json` — worker envelopes, commands, results, events.
  - `docs/api/renderer-protocol.v1.schema.json` — request/response/manifest.
  - `docs/api/capture.v1.schema.json` — visual capture/annotation/round schema (mirrored by
    `packages/annotations` TypeScript types and fixture tests).
- `ATRIUM_UPDATE_MCP_SCHEMA=1 cargo test --locked -p atrium-contracts --test p3_07_mcp`
  regenerates `schemas/mcp-tools.json` with the MCP tool input and output schemas.
- `cargo test --locked -p atrium-contracts --all-targets` fails if committed artifacts differ from generated
  output or if required fixtures/round-trip tests fail. Schemas have stable `$id` URLs, sorted
  property/required lists, no host-specific paths or timestamps, and no secrets.
- Contract tests in `atrium-contracts`: round-trip every DTO fixture, validate fixtures against
  exported JSON Schema, reject unknown fields where strict, and pin error/event fixtures.

### 5.2 Compatibility & versioning rules

- REST major version is in the path: `/api/v1`. Within v1 only additive changes are allowed:
  new endpoints, new optional fields, new response fields, new event types, new typed error codes
  (clients fallback to status), new optional scopes. Never remove/rename a field, change its type,
  make an optional request field required, tighten validation on previously valid requests, or
  change status semantics without `/api/v2`.
- Response/event enums are **open** for forward compatibility: clients must tolerate unknown enum
  values; request validation rejects unknown enum values unless the field is explicitly marked
  extensible. Request DTOs are strict (`deny_unknown_fields`) for command/config inputs.
- Deprecation: mark in OpenAPI (`deprecated: true`), send `Deprecation` and `Sunset` headers,
  and keep at least 2 minor releases or 90 days (whichever is longer) before removal in a new
  major version. Maintain a changelog in `schemas/CHANGELOG.md`.
- Events: versioned per `type` `version`; additive payload fields stay in the same version.
  Version bump required for incompatible payload changes; producers may dual-publish old/new
  versions during transition; consumers declare which versions they understand.
- Worker, renderer and capture protocols carry their own integer `protocol_version` (§6–§8),
  negotiated at registration/handshake and independent of the REST path version. Renderer
  `manifest_version` and capture `schema_version` are separate from `protocol_version`.
- Contracts are code-reviewed like APIs: breaking wire changes require an ADR update and a
  migration note; generators must fail CI on drift.

## 6. Worker protocol envelope v1

Transport: HTTPS JSON under `/api/v1/worker/*` with `Authorization: Bearer atr_agt_...` and
`X-Atrium-Protocol: 1`. No cookies, no query credentials. Every request/response is a versioned
DTO in `atrium-contracts::worker`; all secrets are redacted before logging.

### 6.1 Registration, capabilities and heartbeat

`POST /api/v1/worker/register` (idempotent for an existing `worker_id` under the same token):

```json
{
  "protocol_version": 1,
  "worker_id": null,
  "name": "wsl-worker-1",
  "version": "0.1.0",
  "build_commit": "9f2c1ab",
  "os": "linux",
  "arch": "x86_64",
  "capabilities": {
    "command_kinds": ["opencode", "command", "git", "design.render", "design.generate", "worker.update"],
    "sandboxes": ["bubblewrap", "docker", "process"],
    "toolchains": [
      { "name": "node", "version": "22.11.0", "path_class": "project_local" },
      { "name": "dotnet", "version": "10.0.100", "path_class": "project_local" }
    ],
    "renderers": [
      { "name": "static-html", "adapter_version": "0.1.0", "protocol_versions": [1] },
      { "name": "playwright-web", "adapter_version": "0.1.0", "protocol_versions": [1] }
    ],
    "opencode": { "version": "0.15.2" }
  },
  "capacity": { "slots": 2, "labels": ["wsl", "gpu-none"] }
}
```

Response: `{ "worker_id", "protocol_version": 1, "server_time", "heartbeat_interval_ms",
"lease_ttl_ms", "claim_wait_max_ms", "desired_state": "run" }`. `desired_state` is
`run|pause|drain|update`. Protocol mismatch returns `400/426 protocol_unsupported`; stale builds
are reported in heartbeat so Ops and the server can gate work (renderer/worker self-update keeps
binaries and adapters in sync).

`POST /api/v1/worker/heartbeat` body: `{ "worker_id", "status": "idle|busy|draining|updating|degraded",
"active_leases": [{ "command_id", "lease_id", "progress": 0.4, "started_at" }],
"load": { "used_slots": 1, "capacity_slots": 2 }, "build_commit", "version", "capabilities_digest" }`.
Response: `{ "server_time", "desired_state", "lease_ttl_ms", "cancel_requested": ["<command_id>"],
"protocol_version" }`. Missed heartbeats past `lease_ttl_ms` make the worker offline; leases expire
server-side (infrastructure failure, not a task attempt). Revoked token/worker returns `401`.

### 6.2 Claim, lease and command envelope

`POST /api/v1/worker/claim` body: `{ "worker_id", "available_slots": 1,
"supported_kinds": ["opencode", "command", "git", "design.render"] , "wait_ms": 25000 }`.
Server long-polls up to `min(wait_ms, claim_wait_max_ms)`, returns `200 { "command": ... }` or
`204` when none. Claim is transactional (`SKIP LOCKED` + lease) and scoped to the worker's
allowed projects and advertised capabilities.

Command envelope:

```json
{
  "protocol_version": 1,
  "command_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10",
  "idempotency_key": "cmd:0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10:attempt:1",
  "attempt": 1,
  "kind": "opencode",
  "lease_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e11",
  "lease_token": "<opaque single-use lease credential>",
  "project_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00",
  "task_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03",
  "run_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e04",
  "issued_at": "2026-12-15T12:34:56.789Z",
  "expires_at": "2026-12-15T12:36:56.789Z",
  "payload": {}
}
```

Common envelope fields are never duplicated in payload. Lease credentials are high-entropy,
scoped to one command/attempt, checked on every event/result/extend call, and never persisted in
logs or artifacts. The worker renews leases with `POST /api/v1/worker/leases/{lease_id}/extend`
(body `{worker_id, lease_token, extend_ms}`; response `{lease_id, expires_at}`) before half the
TTL elapses; lease expiry/reassignment returns `409 lease_lost`.

Command kinds and payload sketches (all worktree paths are worker-local; the server sends logical
keys/branches, never host secrets):

| `kind` | Payload | Result `result` |
|---|---|---|
| `opencode` | `run_id`, `role`, `prompt: {text, sha256, bytes}` (server-rendered, byte-capped, redacted), `worktree`: `{worktree_key, branch, base_ref}`, `opencode: {agent, model?, session_id?}`, `evidence_refs` (captures/annotations/knowledge with citations), `budget: {timeout_ms, max_cost_micros?, max_tokens?}`, `allowed_tools` | `session_id`, `summary`, `changed_files`, `commit_sha?`, `usage: {input_tokens, output_tokens, cost_micros}`, `artifacts` |
| `command` | `argv: string[]` (no implicit shell; `["sh","-lc",...]` only if project profile explicitly declares it), `cwd` (relative to worktree), `timeout_ms`, `max_output_bytes`, `env` (allowlisted non-secret additions only), `sandbox_profile` | `exit_code`, `stdout_ref`/`stderr_ref` (artifact or bounded inline), `duration_ms`, `timed_out` |
| `git` | `action`: `worktree_ensure` \| `worktree_sync` \| `commit` \| `diff` \| `cleanup`, `repo_url`, `worktree_key`, `task_id`, `run_id`, `branch`, `base_ref`, `commit_message?`, `expected_head?` | `branch`, `head_sha`, `commit_sha?`, `changed_files?`, `diff_stat?`, `conflict?` |
| `design.render` | `adapter` (`static-html` \| `playwright-web` \| `blazor-static`), `source_commit`/`source_ref`, `adapter_config`, `variants: [{id, name, viewport, route?, theme?}]`, `limits` (bounded by server caps), `output_prefix` | `manifest` (normalized, §7), `artifacts` refs, `adapter_versions`, `warnings` |
| `design.generate` | `job_id`, `study_id`, `round_id`, `request_id`, `study_title`, `brief`, `annotations[]`, `visual_evidence: [{label, note, artifact_id?, mime?}]`, `variants: [{id, name, viewport, route?, theme?}]` (2-3), `limits`, `output_prefix`, `source_ref`/`source_commit`, `default_branch`, optional `project_description`/`repository_url` | `manifest` (normalized, §7), `artifacts` refs, `adapter_versions`, `warnings`, `source_ref`/`source_commit`, `isolated_ref`, `isolated_commit`, `generation_metadata` |
| `worker.update` | `target_version`, `expected_commit`, `artifact_url`, `sha256`, `signature`, `restart_policy` (`drain_then_restart`), `drain_timeout_ms` | `installed_version`, `restart_scheduled`, `drained` |

`design.generate.limits.wall_timeout_ms` is the plan's Designer session limit
(1–3,600,000 ms). New plans use the project agent timeout or the configured server
default. Retries reuse the stored limit, including on legacy plans. Manual
`design.render` keeps the 180,000 ms ceiling in §7. Both use the same artifact caps.

For a manual render or preview rebuild, the worker constructs the logical upload
path as `<output_prefix>/<manifest path>`. The HTTP receipt must match the project,
kind, MIME type, SHA-256 and byte count. The uploader returns the logical path to
the dispatcher. After checking that path, the dispatcher uses the exact manifest
path in `run.artifact_declared` and both copies of `artifacts` in the result.
For example, `out/variants/desktop/index.html` becomes `variants/desktop/index.html`.

The study detail may include `render_availability: { adapters, gate? }`. The
adapter list uses wire names in a stable order. A gate is one of `loop_paused`,
`outside_schedule`, `task_only`, `generation_only` or `project_inactive`.
This snapshot exposes no worker identities and reserves no capacity.

`POST …/studies/{study_id}/generations`, `…/renders`, both
`…/{job_id}/retry` actions and `…/variants/{variant_id}/rebuild` accept
`Idempotency-Key`. Retain the same account, route, body, `expected_revision`
and `If-Match` on a transport retry. A matching submission returns the current
resource with `replayed: true` and `X-Atrium-Idempotent-Replay: true`. Reuse
with changed parameters returns 409. An explicit retry action uses a fresh key
and a current revision. Retry action receipts use the 24-hour visual request
cache. Generation, render and rebuild submission receipts follow their job
lifetime. A new rebuild attempt can keep the same study revision.

Migration 0093 preserves historical keys. Generation and render receipts
without stored conditional headers can only be recovered unconditionally by
the original account with read access. When the original acknowledgement
cannot be proven or the resource changes, replay requires `design:read`.
Selected Capture sources also require `capture:read` and `artifact:read`;
linked tasks require `task:read`. The server rechecks availability before
replay. A competing render or rebuild conflicts with an occupied study slot.

For an active or retryable generation, replay verifies the saved plan against
the current study revision, title, brief and selected notes. For a terminal
job without a retry, it verifies the historical plan and current source access.
The server owns the variant templates and output prefix. A matching payload
hash alone cannot change either. Missing Capture evidence returns 404; an
unverifiable plan returns 409. Replay cannot dispatch, reserve or advance the
study. An authorized cancellation can still stop the original funded command
and release its reservation. If the job cannot be returned safely afterward,
409 explicitly reports that cancellation committed. Reload the study.

The dispatch key `design.generate:{job_id}:attempt:{attempt}` and reservation
`design-generate:{job_id}:command:{command_id}` identify a paid request.
A queued retry must retain proof of its previous claim and settlement even
while `command_id` is null. A pre-claim expiry or price change permits a new
dispatch for the same attempt only after the previous unclaimed command was
cancelled and its reservation released. Late usage requires the original
worker, lease, claim audit, attempt and reservation. A replaced job pointer
cannot transfer a charge, cancellation or publication to another study.

For manual renders, verify the command ID, attempt key, `request_id` and both
copies of the plan. A rebuild binds its own attempt to one render job and
command. An unverified binding excludes the affected job from the preview
descriptor and blocks replay, attachment and retry. A damaged reference may
be corrected during terminal settlement of the identified original command.
Rejected renewal, upload and progress requests leave it unchanged.

The generation plan and final command must each fit 65,536 bytes in PostgreSQL
JSONB text form. A changed, unreadable or oversized plan is a configuration
failure. The server keeps the original evidence for diagnosis. A delivery
receipt stores the worker reply separately from the server's command outcome,
so replay of a successful worker reply cannot publish missing artifacts.

A worker that cannot execute a kind it claimed returns a typed `failed` result with
`classification: "infrastructure"` (e.g. `toolchain_missing`), not a hang. Merge/review/retry
decisions remain server-side deterministic rules; `git` commands report facts only.

### 6.3 Results, errors, streamed events and idempotency

`POST /api/v1/worker/commands/{command_id}/result` (body includes `worker_id`, `lease_id`,
`lease_token`, `idempotency_key`, `status: "succeeded" | "failed" | "cancelled"`, `started_at`,
`finished_at`, kind-specific `result`, `usage`, `artifacts: [{kind, path, sha256, size_bytes,
mime}]`, `error?`). Result submission is idempotent per `(command_id, attempt)`: repeating the
same payload returns the stored response; a different payload for a finalised attempt returns
`409 conflict`. A stale token or expired lease returns `409 lease_lost`. A cancelled or expired
command can settle late usage only with proof of the original lease. This never renews the lease
or permits completion, publication or merge.

For `run_task`, `result.agent.stats.ai_usage` separates implementation and review. A started
session with no counters has unknown usage. A phase with no session or counters is omitted;
an unstarted correction does not change totals from a completed review. A failure before
any session can report `result.failure.diagnostics.model_session_started: false`. The server
releases the reservation without adding an unknown charge only when the failure evidence is
consistent across run, reviewer and command diagnostics. Recorded sessions or usage take
precedence. For a [prepared commit](tasks/verify-existing.md) the only billable phase is review.

Review prompts include bounded, redacted evidence. The worker first collects a two-line-context
diff; if it exceeds 32,000 bytes or the command output limit, it requests a zero-context diff
within the same timeout. Neither pass runs external diffs or text conversion. The renderer
accounts for the escaped text and section boundaries before dividing the remaining space among
items. Large patches may still require read-only inspection of the prepared checkout.

Error object: `{ "code": "sandbox_unavailable", "classification": "infrastructure" | "task",
"retryable": true, "message": "...", "details": {} }`. `classification` is validated by the shared
`RunFailureClassifier` in `atrium-core` (infrastructure: worker/OpenCode offline, worktree,
timeout, lease loss, sandbox/render environment, artifact IO; task: verify/test failure, review
rejection/task code errors). The worker reports facts; the server maps to retry/budget/block
decisions, and never trusts a worker to turn a task exhaustion into infrastructure.

Streamed run events: `POST /api/v1/worker/commands/{command_id}/events` body
`{ "worker_id", "lease_id", "lease_token", "events": [{ "worker_seq": 1, "type": "run.log",
"occurred_at": "...", "payload": {} }] }`. `worker_seq` is strictly increasing per command
starting at 1; batches are idempotent (server ignores `worker_seq` already stored and returns
`{ "accepted_up_to": 12 }`). Event types: `run.started`, `run.progress`, `run.log`
(bounded/redacted; large logs become artifacts), `run.artifact_declared`, `run.phase_changed`,
`run.heartbeat`. The server persists `RunEvent` rows and emits realtime envelope events (§4).
Events for a lost lease are rejected with `409 lease_lost`.

Idempotency and lease-loss rules:

- Command delivery is at-least-once. Re-delivery after a crash/expiry uses a new `lease_id` and
  incremented `attempt` but the same `command_id` and idempotency key prefix; workers must make
  side effects idempotent (e.g. worktree commit checks expected base/head, artifact uploads are
  content-addressed, event batches de-duplicated by `worker_seq`).
- On `409 lease_lost`, cancellation request, or failed lease renewal, the worker must stop the
  command: kill the process group/sandbox, abandon uncommitted work, and submit no result. It must
  not merge, push, or publish artifacts under a lost lease. Server reconciliation records an
  infrastructure failure and requeues on the infrastructure budget without consuming a task
  attempt.
- A busy delivery may return `409 conflict`, `error.retryable: true` and a positive
  `error.details.retry_after_ms` after a database lock conflict rolls back. Retry only
  the original event, result, renewal, checkout result or artifact upload while its
  lease is valid. An ambiguous upload outcome requires recovery. See
  [worker delivery](tasks/lease-delivery.md#temporary-delivery-conflicts).

### 6.4 Signed worker updates and build compatibility

`POST /api/v1/ops/updates` schedules an ordered set of workers. A global owner or
admin must hold a valid session with CSRF or a writable PAT with `ops:admin`.
This scope grants instance-wide worker administration. The project allowlist
limits access to project data, including checkout history. Project permissions
alone never authorize updates. Team-restricted PATs cannot use these Ops routes.
At commit the original credential, grants and manifest validity window must still
hold. The full commit, configured version, adapter versions and required protocols
are checked on replay too. Reuse an `Idempotency-Key` only with the same signed
request. `GET /api/v1/ops/updates` and `GET /api/v1/ops/updates/{job_id}` expose the
job history. Read access requires the same global role; PATs need `ops:read` or
`ops:admin`.

The signed worker and manifest must agree on the entire lowercase 40- or
64-digit commit and exact SemVer string, including build metadata. Whitespace
padding is invalid. Each adapter occurs once and has a SemVer version and
1–8 distinct positive protocol numbers. A bundle includes all three adapters
and each supports protocol 1. Registration, heartbeat and the server's renderer
policy use the same adapter checks. Workers can omit manual rendering support.

The worker's bound agent token needs `worker:update`:

1. `POST /api/v1/worker/update-jobs/claim` returns 204 while live command or
   checkout leases remain. A delivered job contains the signed manifest, current
   state and `attempt`. Redelivery increments that number. A managed claim binds
   `worker_id` to `expected_job_id` (canonical UUIDv7). If the eligible job
   differs, return 409 before issuing any attempt. An omitted pin retains the
   ordinary v1 claim. Reject `null` or a malformed ID. After an uncertain
   transition, request redelivery of that exact job and verify its identity,
   payload, signature and strictly increasing attempt before proceeding.
2. `POST /api/v1/worker/update-jobs/{job_id}/state` echoes the attempt. Omitting it
   denotes the first delivery. Reports follow `requested → verified → draining →
   installed → restarted` or end at `failed`. A replay must describe identical
   normalized evidence. Conflicting evidence or an old attempt returns 409.
3. Wait for `verified` and `draining` acknowledgements before installing. The
   worker verifies every signed component before activating it. Report `installed`
   with the exact signed `installed_version`, `drained: true`, and
   `restart_scheduled: false`. Require a matching acknowledgement before requesting
   restart. A failed handoff retains the installation record. Report `restarted`
   with `restart_scheduled: true` after the handoff. Both transitions require the
   explicit flag on every delivery, including a retry after a lost response. The
   next registration identifies the running binary.

`GET /api/v1/ops/workers` and `GET /api/v1/ops/workers/{worker_id}` require a
global owner or admin. A PAT needs `ops:read` or `ops:admin`. The detail's
`active_update_job_id` identifies a job even outside the recent history.
`status` and `wire_status` reflect effective health. Only an explicit
`update_recovery_available: true` indicates that the stored worker state and
lease checks passed for the active job at the snapshot time. Check permissions
separately. Treat an absent flag as false.

`POST /api/v1/ops/actions/workers/{worker_id}/project-allowlist` extends one
existing worker's agent-token project allowlist by exactly one project without
rotating the token or restarting the worker. It accepts only an interactive
global owner/admin cookie session with CSRF; PATs (even `ops:admin`), agent
tokens and ordinary accounts are denied. The request carries a typed
`reason_code`, optional bounded `note`, `project_id`, `confirm_project_name` and
`confirm_worker_name`. The operator must first prepare the project clone on the
worker, because adding the binding never starts the target loop. In one
transaction the server locks the unrevoked worker, its single valid bound agent
token (unrevoked, unexpired, no team restriction, valid scopes with
`worker:claim`), the active non-deleted target project and its paused or stopped
loop. Missing/ambiguous bindings, revoked/expired tokens, mismatched
confirmations, active/draining loops and archived/deleted projects are refused
with no changes. Only one `agent_token_projects` row is inserted (`ON CONFLICT
DO NOTHING`); token secret, scopes, expiry, creation/update timestamps, worker
registration and unrelated grants stay byte-for-byte unchanged. Action replay is
safe: `Idempotency-Key` returns the stored response, a repeated logical call
returns `added: false, replayed: true` with no duplicate row, and audit/event
records (`ops.worker_project_allowed`) are redacted and secret-free. A normal
`GET /api/v1/ops/workers/{worker_id}` shows the persisted allowlist immediately;
the same worker token can claim the new project's work on its next request once
the loop is started separately. Before commit the action re-checks the
interactive session/account credential and the bound token expiry against the
current clock; a credential or token that expires while waiting on locks causes
the whole transaction (including audit, event and idempotency writes) to roll
back. Idempotency replays also re-check the session/account before returning the
stored response.

If the worker can no longer report an interrupted update, an operator with
the scheduling grant can close that one job. Stop the service and inspect the
installation first. Use `GET /api/v1/ops/updates/{job_id}` to check its state.
`POST /api/v1/ops/updates/{job_id}/abandon` requires `worker_id`, `expected_status`,
`attempt` and `sha256` (the worker binary digest) from this response and explicit
`worker_stopped: true`.
The worker must be offline and unrevoked, with no recent registration or
heartbeat and no live command or checkout lease. The server locks both rows,
checks the observed state and records `failed` / `operator_abandoned` with the
operator's identity, preserving installation evidence. A race or repeat returns
409. Refresh after any uncertain result. Ops expires the confirmation after 60 s.
This only releases the server hold; inspect local `pending` state separately
before restarting. `operator_abandoned` and `worker_revoked` are reserved for
the server. See [the recovery procedure](../deploy/wsl/P3-09-UPDATES.md).

The server records build and renderer compatibility at registration, heartbeat
and `POST /api/v1/ops/updates/stale-builds/refresh`. The refresh is atomic under the
original Ops write grant. `GET /api/v1/ops/updates/stale-builds` previews current
reports without changing them. The worker detail carries the last persisted
assessment. The server redacts worker-supplied diagnostic fields before storing
new reports and when reading historical reports and reasons. A change to a
stale assessment produces one `worker.stale_build` event and one audit record.
`stale_build` blocks both Design command kinds. An adapter-only mismatch sets
`stale_renderer`, hides manual adapters and stops `design.render`. Manual
rendering requires a validated registration assessed under the current policy,
even when that policy lists no required adapters. After an upgrade, wait for
registration, heartbeat or an authorized refresh. `design.generate` has its own
static output verification.

## 7. Renderer adapter protocol v1 (sketch)

`atrium-renderer` launches external adapter processes inside the worker sandbox and speaks a
newline-delimited JSON protocol over stdin/stdout. Adapters are stack-specific executables
(first-party: `static-html`, `playwright-web`, `blazor-static`); server and Design Studio never
know stack details.

### 7.1 Request / response contract

One JSON request on stdin (one line), then adapter stdout NDJSON messages; stderr is captured as
bounded diagnostics (never returned raw to clients without redaction). Exit 0 only after a
terminal `result` or `error` message.

```json
{
  "protocol_version": 1,
  "request_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20",
  "action": "validate | render",
  "adapter": "static-html",
  "adapter_config": { "entry": "index.html", "styles": "built" },
  "project": { "project_id": "...", "source_dir": ".", "source_commit": "9f2c1ab" },
  "output_dir": "out",
  "variants": [
    {
      "id": "desktop",
      "name": "Desktop 1440",
      "viewport": { "width": 1440, "height": 900, "device_scale_factor": 1 },
      "route": "/",
      "theme": "light"
    }
  ],
  "limits": {
    "wall_timeout_ms": 180000,
    "cpu_seconds": 120,
    "memory_bytes": 2147483648,
    "address_space_bytes": 6442450944,
    "max_artifacts": 200,
    "max_artifact_bytes": 26214400,
    "max_total_artifact_bytes": 134217728,
    "max_output_bytes": 1048576
  }
}
```

Stdout messages: `{ "type": "log", "level": "info|warn|error", "message": "..." }`,
`{ "type": "progress", "phase": "validate|build|serve|render|capture|normalize", "percent": 40 }`,
terminal `{ "type": "result", "manifest": { ... } }` or
`{ "type": "error", "error": { "code": "...", "classification": "infrastructure" | "task",
"retryable": false, "message": "...", "details": {} } }`. Unknown message types are ignored by
the orchestrator within protocol 1; malformed lines fail with `protocol_error` (infrastructure).

Normalized manifest (`manifest_version: 1`):

```json
{
  "manifest_version": 1,
  "request_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20",
  "adapter": { "name": "static-html", "version": "0.1.0", "protocol_version": 1 },
  "source_commit": "9f2c1ab",
  "generated_at": "2026-12-15T12:34:56.789Z",
  "variants": [
    {
      "id": "desktop",
      "name": "Desktop 1440",
      "viewport": { "width": 1440, "height": 900, "device_scale_factor": 1 },
      "route": "/",
      "preview_path": "variants/desktop/index.html",
      "screenshot_path": "artifacts/desktop.png",
      "artifact_paths": ["variants/desktop/index.html", "artifacts/desktop.png"],
      "warnings": []
    }
  ],
  "artifacts": [
    {
      "path": "artifacts/desktop.png",
      "kind": "screenshot | preview_html | pdf | css | asset | log | metadata",
      "mime": "image/png",
      "sha256": "sha256:...",
      "size_bytes": 48213,
      "variant_id": "desktop"
    }
  ],
  "warnings": [],
  "metadata": { "toolchain": { "node": "22.11.0" }, "build": { "tailwind_from_source": true } }
}
```

- All artifact paths are relative POSIX paths under `output_dir`; absolute paths, `..`, drive
  prefixes, symlinks, hardlinks outside the output tree, undeclared files, oversized counts/sizes
  and mismatched hashes are rejected (`manifest_invalid` / `artifact_io_failed`). Ordering is
  deterministic. Adapters must rebuild Tailwind/CSS and assets from source for the requested
  commit; copying stale committed build outputs is a protocol failure.
- The orchestrator scans and sanitizes preview HTML/CSS/SVG before storage/preview serving
  (`docs/SECURITY.md` §4.5): strip scripts/handlers/external URLs, enforce CSP and sandboxed iframe serving;
  never execute variant scripts on the Atrium origin.

### 7.2 Error classification

| Error code | Classification | Notes |
|---|---|---|
| `toolchain_missing`, `toolchain_mismatch` | infrastructure | dotnet/node/etc. not resolved in sandbox |
| `sandbox_unavailable`, `sandbox_start_failed` | infrastructure | bwrap/docker failure |
| `sandbox_limit_exceeded`, `timeout`, `oom`, `output_limit` | infrastructure | process killed by limits |
| `renderer_crash`, `protocol_error`, `manifest_invalid` | infrastructure | adapter defect/process failure; never consumes task attempt |
| `artifact_io_failed`, `hash_mismatch` | infrastructure | storage/IO failure |
| `build_failed` | task | project source/compile error attributable to the change |
| `config_invalid` | task | missing/invalid project adapter profile config (blocks/splits for review per core rules) |
| `validation_failed` (validate action) | task | declared source/config violates adapter requirements |

The adapter emits `code` + proposed classification; the orchestrator validates it against the
shared mapping in `atrium-core` (`RunFailureClassifier`) and rejects unknown/mismatched
classifications as protocol errors. Infrastructure errors never consume task attempts or stop
the repeated-failure gate; task errors flow through normal retry/review rules.

### 7.3 Sandbox plan and limits

Adapters run under worker-configured sandbox mode, with a source snapshot (git archive of the
commit, no `.git`, no untracked/ignored files, no `.env`/keys/credentials) mounted read-only, a
fresh writable output directory, a temporary HOME, and an allowlisted environment (`PATH` with
project-local toolchains only, `DOTNET_ADD_GLOBAL_TOOLS_TO_PATH=false`, project-local caches
read-only). No host HOME, SSH agent, Docker socket, database URL, API tokens or server secrets are
mounted; network is disabled unless an adapter profile explicitly allows a restricted endpoint
(never for first-party offline adapters).

- **bubblewrap** (default Linux/WSL): unshare user/pid/net/mount/ipc/uts, `--die-with-parent`,
  `--new-session`, `--clearenv` + minimal env, read-only source/toolchain binds, tmpfs work/tmp,
  output-only writable bind. Enforce wall timeout, CPU, memory, file size, file descriptors and
  process limits via cgroup v2/RLIMITs; **do not set a low per-UID `RLIMIT_NPROC`** (breaks
  user namespaces/threads — AgentAtrium lesson). Provide adequate virtual address space for
  .NET/GC (`address_space_bytes`, never too low — Redline lesson), and resolve `dotnet` to the
  project-local toolchain mount. Kill the whole process group/session on timeout or lease loss.
- **docker** (alternative): non-root user, `--network none`, `--read-only`, tmpfs `/tmp`,
  `--cap-drop ALL`, `--security-opt no-new-privileges`, cgroup memory/CPU/pids limits, only snapshot
  read-only and output writable mounts, no docker socket, wall timeout and process teardown.
- **process** (dev/Windows fallback, explicitly not a security boundary): restricted temp working
  directory, env allowlist, Job Object/process-tree kill, output/time/file caps, path containment
  checks. Only used when configured for trusted local development; multi-tenant/untrusted projects
  require bubblewrap or Docker.
- All modes enforce: configured worktree/root containment (canonicalized paths, reject traversal
  and symlink escape), bounded stdout/stderr and artifact sizes, no host registry/PATH/Event
  Log/WSL config writes, and infrastructure classification for sandbox/limit/IO failures.

### 7.4 Versioning

- `protocol_version` is an integer major, currently `1`. Workers/adapters advertise supported
  versions; orchestrator requires an exact match or documented compatible range. Within v1,
  additive manifest fields and new optional request fields are allowed; consumers ignore unknown
  fields. Removing/renaming fields, changing semantics, or new required fields bump the protocol
  version and `manifest_version` as applicable.
- `adapter.version` is semver reported in registration/heartbeat and manifests. A project profile
  selects adapter by name and optional version constraint. Renderer/worker self-update must keep
  binaries and adapter packages in sync; a stale renderer is an infrastructure failure
  (`renderer_stale_build`) reported in heartbeat and Ops.

## 8. Capture / annotation schema v1 (sketch)

Shared canonical schema lives in `atrium-contracts` JSON Schema and `packages/annotations`
(TypeScript geometry/validation used by both the MV3 extension overlay and the Tauri capture
window). `schema_version` is an integer; v1 is described here. Submitted rounds are immutable;
edits create new local drafts or a new round.

Every human `intake` or `revision` attached to a task is a required input,
including on ordinary implementation tasks. An unselected worker proof is
an output. Selecting a proof records the source round as well as the original
capture. Historical links with no source round can identify only the original
upload. A new submission during a started or uncertain merge returns
`409 conflict` with `details.reason_code = "merge_started"`. Exact retries
of a committed submission can still return their original receipt.

The server verifies both inputs and the worker's selection before permitting
review and merge. A lost merge lease whose original input identity cannot be
verified emits `run.event` with `event_type: "merge.evidence_unverified"`.
The original review and merge command remain available for reconciliation.
`merge.evidence_verified` records a successful retry claim after recovery.
Neither event proves that Git has completed the merge.

`RunView.merge_evidence_held_at` is the authoritative, optional timestamp
of this hold. It appears on task and project run lists, run detail and MCP.
Placing or lifting the hold advances the run revision and emits a system
event with that revision. Only a retry of the original merge can report a
successful check. A terminal transition removes the hold without emitting
`merge.evidence_verified`. Worker progress cannot change the hold. The
review fingerprints stay private to the server.

Run detail and `atrium_run_evidence_get` expose `failure.merge_reconciliation_required`
on failed runs. It is true when the server issued a merge and an infrastructure
failure left the outcome unconfirmed. Before another implementation, check the
target branch for the reviewed commit and submit the result through interactive
recovery. The flag applies to one run, even when the last event page omits the
merge. A later builder outage has its own diagnosis. Merge errors leave the
reviewed commit's `verify.output` intact.

`run.status_changed` and `run.event` may include `task_id`. Use it to
refresh the task's run list. Distinct event IDs can share a resource
revision. `review.decision` has its own revision sequence; it requires a
fresh read of the referenced run and its evidence.

`RunView.agent_released_at` marks a released assignment. Task and project run
lists, run detail and MCP retain the historical `agent_id` and model. A review
can remain active after releasing its agent. The shell still counts the run;
the roster stops reporting it as current work. A system `run.event` with
`event_type: "run.agent_released"`, the new revision and a matching audit
record this transition. A worker log with the same label has no such effect.

### 8.1 Visual capture

```json
{
  "schema_version": 1,
  "id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e30",
  "project_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00",
  "task_id": null,
  "run_id": null,
  "round_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e31",
  "kind": "screenshot | video | trace",
  "source": "extension | desktop | agent_proof",
  "created_at": "2026-12-15T12:34:56.789Z",
  "created_by": { "kind": "user", "id": "..." },
  "url": "https://example.test/checkout",
  "page_title": "Checkout",
  "viewport": {
    "width": 1440,
    "height": 900,
    "device_scale_factor": 1,
    "scroll_x": 0,
    "scroll_y": 0
  },
  "media": {
    "artifact_id": "...",
    "sha256": "sha256:...",
    "mime": "image/png",
    "size_bytes": 48213,
    "width": 1440,
    "height": 900,
    "duration_ms": null,
    "fps": null,
    "frame_count": null
  },
  "annotations": [],
  "trace_artifact_id": null,
  "summary": "Optional plain-text summary (max 4000 chars)."
}
```

- `width`/`height` in `media` are the **natural** pixel dimensions (after EXIF/orientation,
  device-pixel-ratio accounted for). All annotation coordinates are normalized floats in `[0,1]`
  relative to those natural dimensions, origin top-left, `x` right, `y` down — never CSS pixels
  or viewport-relative coordinates. Out-of-range/non-finite coordinates fail validation
  (`invalid_coordinate`); UI clamps pointer drag during interaction and validates before submit.
- `kind = trace` carries a trace artifact reference (`trace_artifact_id` or `media` JSON artifact);
  screenshot/video captures may attach an optional trace. Trace JSON v1 (`version: 1`) has
  `console`, `network` (method/url/status/duration; headers/cookies/query tokens scrubbed),
  `actions` (click/key/navigation timestamps, no keystroke text by default) with explicit size
  caps; recording/debugger capture is behind an explicit user action.
- Video: `duration_ms` required, integer `timecodes_ms` are from media start; viewport/media
  dimensions are those of the recorded video frames. Contact sheets and annotated frames are
  derived artifacts, never the source of truth.
- Capture uses the finite player duration or, for supported streaming WebM,
  the last video presentation timestamp as the annotation endpoint. If no
  positive span can be measured, the local draft flags the recorder time as
  an estimate. `capture_elapsed_ms`, `timeline_estimated` and the largest
  observed `frame_gap` of at least one second belong to local drafts and
  offline exports only. New browser recordings omit unmeasured
  `fps` and `frame_count`. Stored numeric values on older drafts survive retry.
- The server checks supported WebM/MP4 headers against the declared geometry
  and known duration. A streaming WebM can omit its duration. This bounded
  header check cannot attest every decoded frame, cadence or final timestamp.
  Preview generation has separate [opt-in limits](runbooks/visual-decoder.md).
  The four `timestamps_ms` in a WebM contact sheet are actual frame times in
  strictly increasing order, from zero through `duration_ms` inclusive.

### 8.2 Annotations, shapes, panel notes and timecodes

Common fields: `id` (UUIDv7), `type`, geometry fields, `style: { "color": "#RRGGBB",
"stroke_width": 0.003, "opacity": 1.0 }` (`stroke_width` is a fraction of `min(media.width,
media.height)` so rendering is resolution-independent; hex color validated), optional `time`
(required for video annotations: `{ "at_ms": 12000 }` for a marker or
`{ "start_ms": 12000, "end_ms": 15500 }` for a range, `0 <= start_ms < end_ms <= duration_ms`),
optional `note` (plain text, max 4000 chars, lives in the side panel — never burned into the
canvas and never rendered as HTML), optional `author`/`created_at` only on server-persisted rows.

Shape types:

| `type` | Geometry (all normalized `[0,1]`) | Rules |
|---|---|---|
| `rectangle` | `{ "x", "y", "width", "height" }` | `width > 0`, `height > 0`, bounds within `[0,1]` |
| `ellipse` | `{ "x", "y", "width", "height" }` | bounding box, same rules |
| `arrow` | `{ "from": {"x","y"}, "to": {"x","y"} }` | endpoints in `[0,1]`, arrowhead derived at render |
| `freehand` | `{ "points": [{"x","y"}...], "closed": false }` | at least 2 points, capped point count; optional simplification |
| `pin` | `{ "x", "y", "number": 3 }` | numbered pin; numbers assigned 1..n in creation order per capture, stable on reorder |

- Notes are displayed in the side panel keyed by annotation id/number; the derived annotated
  image/contact sheet is evidence only. Undo/redo and drafts are client-side; offline export
  (folder/ZIP with `review.md`, `annotations.json`, `AI-PROMPT.md`) uses the same v1 schema as
  fallback.
- Multiple annotations per capture are allowed; order is creation order (`stitch_order` not
  needed in v1). Shapes without notes are allowed (e.g. visual emphasis).

### 8.3 Rounds and proof links

`VisualRound` groups one submission/iteration:

```json
{
  "schema_version": 1,
  "id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e31",
  "project_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00",
  "task_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03",
  "run_id": null,
  "capture_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e30",
  "kind": "intake | proof | revision",
  "round_number": 1,
  "previous_round_id": null,
  "created_at": "2026-12-15T12:34:56.789Z",
  "created_by": { "kind": "user", "id": "..." },
  "summary": "Checkout button overlaps footer at 1440px.",
  "artifacts": [
    { "kind": "annotated_png | screenshot | video | contact_sheet | trace | manifest", "artifact_id": "...", "sha256": "sha256:..." }
  ]
}
```

- A task or run can have many rounds. `round_number` starts at 1 and is monotonic per task
  (`previous_round_id` links the chain). `intake` rounds carry original human annotations;
  `proof` rounds are attached by agent runs/workers as new evidence (screenshots/video/design
  variants) and link `run_id`; `revision` rounds record follow-up human input.
- Original annotations and proof artifacts are preserved side-by-side for review; annotations are
  included in the agent prompt as structured evidence. Visual proof **never bypasses verify/review
  or automerges**; design variants use separate Design Studio domain models/gates (§ ADR-005/006).
- Media/annotation mutations are ownership-checked against project/task/run; invalid round links
  (e.g. run from another project) return 404/422 per §3.3. Upload caps/MIME/path rules are in
  `docs/SECURITY.md`.
- An intake copy retains its source round. An older copy without a selection
  can only reference the original upload and must match its complete ordered
  file list. Missing, changed or expired files prevent linking and confirmation.
  A comparison marks individual unavailable files with `available: false`.
  Confirmation is an acknowledgement only. Worker replay verifies the
  request, proof metadata and current files before returning a receipt.
- Timecodes in a proof round refer to that round's own video. A v1 note has no
  artifact selector: count every `video`, `screenshot`, `annotated_png` and
  `contact_sheet` reference, including unavailable files. A new timed submission
  requires exactly one such reference, a video with a known positive duration.
  Points must fall within the duration; ranges require
  `0 <= start_ms < end_ms <= duration_ms`. The server validates new submissions
  before staging files. Existing receipts still follow the verified replay path.
  In a comparison, show timed overlays and enable seeking only for the matching
  artifact ID and SHA-256. Keep historical text and timecodes readable when the
  file is ambiguous or unavailable. Untimed notes belong to the round.

### 8.4 Visual decisions, comments and attention

- `POST /api/v1/tasks/{task_id}/confirm` checks `RunAction`, the requested
  proof round and the current evidence. The response has
  `acknowledgement_only: true`. `proof.confirmed` changes the visual
  acknowledgement; verification, review and merge retain their own gates.
- Hub submits `POST /api/v1/tasks/{task_id}/stop` with a reason, the displayed
  task's `expected_revision` and the matching `If-Match`. The server uses
  `RunAction` and the normal cancellation service. Refresh after conflicts or
  an uncertain reply before acting again. `task.stop_requested` leaves the
  original media, proof metadata and annotations available.
- Task and round `/comments` accept plain text up to 4,000 characters and
  an optional `parent_id` on the same target. Use the returned cursor to
  read another page. After an uncertain write, refresh before resubmitting.
  Discard displayed threads on loss of access. Proof rounds have their own
  metadata and can receive replies.
- `notification.created` travels on the recipient's account stream. Active
  authors with access receive `proof_ready` for new evidence and
  `agent_finished` for a transition to `succeeded`. Eligible authors and
  project managers receive `needs_attention` on entry to Blocked (including
  a parent) and `review_ready` on `waiting_for_approval`. Submission approvers
  govern queueing. Reply notifications exclude self-replies. The active
  creator with `DesignDecide` receives `design_decision_pending` once per
  study and design round. A design round ID never fills the visual `round_id`.
- The board, needs-attention list and metrics use the same authorized task
  facts. Counts cover matching tasks before the 200-item attention limit.
  A merge in progress can keep the task in Review without a human decision
  pending. Design studies have a separate decision flow.

### 8.5 Archived project transfer

`POST /api/v1/ops/imports` validates a reviewed bundle. A commit requires
the exact `plan_sha256`; an identical replay checks the stored mappings,
history and files. Projects remain archived with stopped loops. The project
snapshot at `GET /api/v1/ops/exports/projects/{project_id}` separates `runs`
and `legacy_runs`. A v1 `artifact_refs` row may include `legacy_run_id` for
an imported run belonging to the same project and task. In that case
`run_id` is null. Other rows omit the field. See the [transfer procedure](cutover/LEGACY_IMPORT.md)
for authorization, limits, binary exclusions and verification.

## 9. MCP / tool surface conventions

- Transport: server-hosted MCP endpoint (`/mcp`, Streamable HTTP) using the same auth extractor
  as REST: owner/admin session or PAT for human/automation clients; agent tokens only for
  worker-scoped tools where explicitly enabled. No cookies-only MCP; bearer required for remote
  clients. Every tool call is authorized with token scopes/project allowlist; project context is
  derived from the token/arguments and re-checked, never trusted from free-form text.
- Tool names are `atrium_<domain>_<verb>` in `snake_case` (e.g. `atrium_project_list`,
  `atrium_task_list`, `atrium_task_create`, `atrium_run_evidence_get`, `atrium_capture_propose`,
  `atrium_knowledge_propose`). Read tools are the default; write tools are explicit, scoped, and
  annotated in tool metadata (`readOnlyHint`, `destructiveHint`, `idempotentHint`).
- Tool input/output JSON Schemas are generated from `atrium-contracts` (exported in
  `schemas/mcp-tools.json`); inputs are strict (unknown fields rejected), outputs reuse REST DTOs
  and the same error envelope inside MCP error content (`code`, `message`, `request_id`,
  `details`). Pagination/filtering follows §1.4.
- Knowledge and general proposals are propose-only: agents/MCP clients can create `Proposed`
  documents or capture/task drafts, never activate knowledge, approve designs, merge, or manage
  tokens. Trusted Orchestrator auto-curator is a dedicated internal path, not an MCP tool. Every
  write carries an idempotency key where supported and produces an audit event + realtime event.
- Tool descriptions and results redact secrets; untrusted content (issue text, uploaded logs,
  web captures, tool outputs) is returned as data with clear boundaries and never interpreted as
  instructions by server-side automation. Token/scope errors follow §3.3 (401/403/404); rate
  limits and payload caps apply identically to REST.

## 10. Change control

- Any change to IDs, envelopes, error codes, event types or protocols updates the Rust
  contracts, exported schemas, fixtures/tests, and this document in the same change.
- Breaking wire changes require an ADR revision and a new major version (`/api/v2`,
  `protocol_version` + 1, event `version` + 1). Additive changes within v1 are allowed and must
  pass `cargo test --locked -p atrium-contracts --all-targets`.

### 10.1 Additive implementation notes (P3–P8 as-built)

- **Scopes:** `ops:action` is added to the PAT catalog for Ops mutations (`ops:read`/`ops:admin`
  remain for Ops reads; all require an active owner/admin account and bearer PAT, never cookie
  or agent token on mutating routes). `design:read|write|decide`, `capture:read|write`,
  `knowledge:read|propose`, `worker:update` and `worker:event` are used as documented in §3.2;
  project-scope exceptions allow `task:read` on board reads, `project:read|run:read` on metrics,
  and `project:read|task:read|run:read` on audit-report reads.
- **Instance role model defaults (AT-S09):** `GET|PUT|PATCH /api/v1/settings/model-defaults`
  exposes instance-wide defaults shared by every project for the four canonical roles
  (`orchestrator`, `reviewer`, `programmer`, `qa`). Each role stores `model` (plain `provider/id`
  with optional `/`-separated ID segments, without a `#variant` suffix, URL userinfo, query
  parameters or percent-encoded credentials) and nullable `variant` separately; initial values are
  `openai/gpt-6.3-astra#high` for orchestrator/reviewer and `deepseek/deepseek-flash` (no variant)
  for programmer/QA. `PUT` is a full strict replacement (`roles` with all four entries); `PATCH`
  updates selected role entries and treats explicit `"variant": null` as clearing the variant.
  Reads return `schema_version: 1`, `revision`, `updated_at`, `roles` and `ETag: W/"<revision>"`
  from one database snapshot; writes require global `owner`/`admin` (project `manager`/`member`
  roles receive `403 forbidden`), session CSRF or a PAT with `ops:admin` (read-only PAT denied),
  reject unknown/credential fields (strict schema, no credentials stored), and require a revision
  precondition via `expected_revision` and/or `If-Match` (omitting both returns
  `validation_failed`; stale revisions return `409 revision_conflict` with
  `details.revision`). Each successful write updates all four persisted rows and records an
  additive `instance.model_defaults.updated` audit row with bounded metadata (`revision`,
  `changed_roles`, `roles` model/variant map) in the same transaction. Migration
  `0050_global_role_model_defaults.sql` seeds the singleton revision and defaults while leaving
  explicit per-project `roles.model` and `agent_instances.model` exceptions untouched. Effective
  model resolution inherits instance defaults for canonical roles when project overrides are null:
  project role/agent read models expose additive `effective_model`
  (`agent.model` > `role.model` > instance default), and `run_task` worker payloads carry additive
  `agent_model` / `reviewer_model` fields used for the corresponding `OpenCode` sessions so
  explicit overrides remain authoritative.
- **Unified model selection (AT-S10):** effective model resolution is one deterministic chain for
  orchestration, implementation, QA and independent review:
  `agent override (agent_instances.model) > team role (team-scoped roles.model for the task/agent
  team) > project role (team_id IS NULL roles.model) > global role default
  (instance_role_model_defaults)`. Only roles without any configured layer return
  `worker_default` (no model reference in `run_task` payloads), allowing the worker default; a
  configured but blank/malformed stored reference or a missing canonical global default fails with
  `409 conflict` instead of a silent fallback. Migration
  `0051_role_model_inheritance.sql` replaces the project-key role constraint with partial unique
  indexes (`roles_project_key_key` for shared roles and `roles_team_key_key` for team roles) so a
  team role override can coexist with the same-key project role. Role/agent read models expose
  additive `effective_model` (full reference), `effective_model_name`, `effective_variant` /
  `effective_model_variant`, and `effective_model_source` / `effective_source` (`agent`,
  `team_role`, `project_role`, `global_default`, `worker_default`); role/agent writes accept
  `provider/id#variant` or separate `model` + validated `variant` fields and clear exceptions with
  `model: null`. `run_task` resolves `agent_model` and `reviewer_model` through the same chain with
  the task team and its deterministic active agent, and `RunTaskPayload` validation rejects
  malformed/blank prescribed model references. Changes apply to subsequent runs; an already
  claimed/running payload keeps the model snapshot it was claimed with.
- **Stop run:** `POST /api/v1/runs/{run_id}/cancel` accepts an optional reason. Desktop sends
  `If-Match: W/"<run revision>"` for the displayed run. Stopping the last active run during
  implementation or review blocks the task with `run_stopped`, returns its unfinished attempt,
  releases its reservation and keeps the spend, decisions and evidence. Explicitly queue the
  blocked task to try again. A repeated stop cannot affect a later run. A stale revision yields
  `409 revision_conflict`. Once any worker has claimed the run's merge, stopping the run or
  cancelling the task yields `409 conflict` with `details.reason_code = "merge_started"` until
  reconciliation, including when a replacement merge is queued after lease expiry.
- **Studio:** `GET /api/v1/projects/{project_id}/design/studies` supports `limit`, `cursor`,
  a case-insensitive title query `q` and `status`. Start a fresh page after a filter change.
  `status=failed` finds studies with `state=generation_failed`; `status=generating` selects
  the generating state even though the compatibility status is `brief_ready`. Use `state` to
  display progress. `POST` to the same collection returns a `DesignStudyDetailView`.
  A successful preview response can contain a placeholder: check `X-Atrium-Preview-State`
  before displaying the bytes. See `docs/api/openapi.json` for supported request bodies,
  revision headers, replay keys, human decisions and preview media types.
- **Study creation retries:** send one `Idempotency-Key` (1–300 printable ASCII bytes after
  trimming) on `POST /api/v1/projects/{project_id}/design/studies` (including Capture) or
  `POST /api/v1/projects/{project_id}/briefs/{brief_id}/design-studies`. Reuse it for retries
  of that input. Use a fresh key for a new action. Omitting the header creates a new study.
  For 24 hours, a matching account, route and key recover the same study, with its current
  `ETag` and `X-Atrium-Idempotent-Replay: true`. No second round, job or charge is requested.
  Changing the request under a retained key returns `409 idempotency_conflict`. Replays check
  current project and source access. Reading later revisions requires `design:read` in
  addition to the creation scopes. The cache stores hashes and the original study ID and
  revision; it does not duplicate the brief, Capture notes or image. A failed transaction
  leaves no key. After expiry the server can accept the key as a new action.
- **Routes (all under `/api/v1` unless noted):** projects/tasks/runs/reviews/loop/SSE/artifacts
  (P2); feedback/unblock/split (P3-02); `/projects/{id}/board`, `/tasks/{id}/children` (P3-03);
  `/projects/{id}/budgets|boosts` (P3-04); `/projects/{id}/knowledge` propose/approve/reject and
  `/me/preferences` (P3-05/P6-03); `/projects/{id}/audit-reports`, `/audit-reports/{id}`,
  remediation (P3-06) and `/audit-reports/{id}/findings/{finding_key}/dismiss|restore` with
  durable finding status `open|created|dismissed` (P9-07); hosted MCP `POST /mcp` with
  `schemas/mcp-tools.json` (P3-07); project
  metrics and `/ops/{metrics,workers,queue,overview,version,logs,alerts,runs,storage,workers/{id}}`
  (P3-08/P7-01); `/ops/admin/*` read metadata and `/ops` static CSP-served UI (P7-02); `/ops/actions/*`
  typed reasoned audited actions (P7-03); worker update/checkout-sync routes (P3-09);
  artifact project upload/list/metadata/delete/restore/retention + `/worker/artifacts` (P4-01);
  renderer protocol v1 + static-html/playwright-web/blazor-static adapter packages (P4-02..05);
  `/projects/{id}/design/...` Design Studio studies/renders/comments/decisions/handoff, the
  activity rail projection `/projects/{id}/design/activity` (P4-06/P9) and Brief-originated study
  links `POST /projects/{id}/briefs/{brief_id}/design-studies` +
  `GET /projects/{id}/design/studies/{study_id}/brief-link` (AT-S07; stores project, Brief
  document/revision/node/screen/state; both require Brief read access in addition to Design
  write/read respectively). `brief_editor` targets graph nodes, `steps` workspace steps and
  `catalog`/`journeys` workspace spec nodes. `journeys:N` requires zero-based frame N.
  The stored index belongs to `brief_revision`. On successful resolution `screen`
  addresses `current_brief_revision`, following a unique matching source across
  frame reordering. A removed or ambiguous frame makes the target unavailable.
  Selection (`selected_node_ids`/`selected_sketch_id`) is checked against the pinned revision.
  Resolution returns `available`, `revision_changed`, `node_removed` (including missing frames)
  or `target_missing` (including archive); the last two require project fallback. An approved
  variant carries its own `variant_id` and `round_id`. No Brief approval change or merge;
  design/artifact preview descriptors/rebuild/recovery (P4-07); `/projects/{id}/captures`,
  `/captures/{id}`, `/tasks/{id}/rounds|visual-proof|visual/compare|confirm|stop`, comments,
  `/me/notifications`, `/projects/{id}/needs-attention`, worker proof-round upload (P5); and
  `/api/v1/me/events` fallback to `/events` for account streams.
- **Events:** the contracts event registry (`KnownEventType`/`EVENT_CATALOG`,
  `docs/api/events.schema.json`) includes P3–P7 additive types for task feedback/unblock/split,
  knowledge approved/rejected/curated, budget wait/boost/spend, audit report/remediation,
  audit finding dismissed/restored, supervisor plan/queue/drain, worker update, checkout sync
  and preferences; remaining
  component-emitted P4/P5 events (`design.*`, `capture.*`, `round.*`, `proof.*`, `comment.*`,
  `notification.*`, `preview.*`, `artifact.*`, `visual.*`) are valid open `EventType` strings per
  the open-enum rule and use bounded/redacted payloads. `design.generation_requested` and the
  Design Studio activity projection are additive for decoupled studies: creation auto-approves the
  brief and requests deterministic generation with zero task rows; legacy `DesignStudy` tasks are
  hidden from board/task/review/needs-attention projections and preserved; only human variant
  approval creates one linked Implementation handoff. An outstanding submission approval or
  missing proof keeps it in Backlog. Design approval never merges a branch.
  Cancelled/superseded automatic generation jobs (for example after a brief edit or revision
  request) are not reported or counted as failed in the activity projection; only a failed latest
  render job or a human-rejected study counts as failed. `CreateDesignStudyRequest` requires a
  non-null `brief`; reusing a handoff `Idempotency-Key` with a different payload (including a key
  first used to replay the auto-created handoff) returns `409 idempotency_conflict`.
- **Design decisions:** `DesignVariantDetailView.revision` tracks preview replacement
  independently of the study. Send `expected_variant_revision` for a variant decision
  on either route; omission selects revision 1. `expected_revision` and `If-Match`
  refer to the study. Replay of a human approval requires the same credential, feedback
  and original preconditions. A changed round, brief or preview requires a fresh read.
  `GET .../design/studies/{study_id}/decision-handoff` requires both `design:read`
  and `task:read`; `POST` also requires `design:decide`. A decision can return a linked
  task ID without the task body. Missing or foreign tasks do not appear in decision links.
- **Handoff events:** `design.handoff_created`, `design.handoff_pending_rebuild` and
  `design.handoff_restored` use version 1 `DesignHandoffEventPayload` with `handoff_id`,
  `study_id`, `variant_id`, `decision_id`, `implementation_task_id` and `pending_rebuild`.
  Only a change to the stored hold emits a pending/restored event. A read can detect
  missing files or an active rebuild immediately, before the next write. Ready diagnostics
  expose `design_waiting_count` for work waiting on Design in the primary dependency group.
- **MCP:** protocol version pinned to `2025-06-18`; bearer PAT only, no cookies, agent tokens
  denied; the 25 tools in `schemas/mcp-tools.json` (project/task/run/knowledge/audit reads,
  board/queue/metrics/loop/agent/transition reads; writes: task create, knowledge propose,
  capture propose, audit finding dismiss/restore); no approve/curate/merge/token/admin tools.
  Audit finding dismiss/restore require `task:write`, are idempotent and never modify tasks or
  delete audit history.
- **Workers/protocol v1:** command kinds are `run_task`, `merge_run`, `design.render`,
  `design.generate`, `checkout.sync` (plus legacy names) with `worker_commands.kind` forward
  migration; optional `RunTaskResult.audit_report`; `design.render` results carry
  `DesignRenderResult`, `design.generate` results carry `DesignGenerateResult`; proof upload
  uses `POST /api/v1/worker/runs/{run_id}/proof-rounds`; update/checkout routes require
  `worker:update`/`worker:execute` scopes.
