# P8-06 mobile thin client API compatibility design spike

Status: **design spike only — no mobile app, no wire-contract change, no schema change, no code
change.** This document reviews the v1 API/realtime/upload/auth surface for future iOS/Android
thin clients and records reusable contracts, gaps, additive recommendations and follow-up
candidates. It does not commit the server or clients to any new endpoint or field.

Date: 2026-12-16. Sources reviewed: [`docs/CONTRACTS.md`](../CONTRACTS.md) (§1–§5, §8, §9),
[`docs/api/README.md`](../api/README.md), [`docs/api/openapi.json`](../api/openapi.json),
[`docs/api/errors.schema.json`](../api/errors.schema.json),
[`docs/api/events.schema.json`](../api/events.schema.json),
[`docs/api/capture.v1.schema.json`](../api/capture.v1.schema.json),
[`docs/ADR.md`](../ADR.md) (ADR-003, ADR-008), [`docs/SECURITY.md`](../SECURITY.md),
[`docs/SPEC.md`](../SPEC.md), [`docs/FEATURE_INVENTORY.md`](../FEATURE_INVENTORY.md),
[`docs/tasks/P8.md`](../tasks/P8.md) P8-06, [`docs/TESTING.md`](../TESTING.md), and the server
source router/contracts under `crates/atrium-contracts/src/**` and `crates/atrium-server/src/**`.

> Contract-baseline note: the committed `docs/api/openapi.json` is the generated baseline
> (58 paths at review time) and does not yet enumerate all additive P4–P7 routes implemented in
> `crates/atrium-server/src/**` (captures/rounds/comments/notifications/preferences/knowledge/
> design/budgets/audit reports/Ops). Endpoint names below were checked against both the committed
> contracts and the current source router; the orchestrator/contract owner must regenerate and
> check `docs/api/*.json` before release. This spike re-reviews the public contract surface and
> does not alter those generated files.

## 1. Scope, method and non-goals

- **Use cases reviewed for a future thin mobile client:**
  - read projects, board/tasks/goals, task detail, runs/evidence, review state, metrics,
    knowledge read, notifications/needs-attention;
  - receive realtime updates/notifications and reconnect/resync;
  - create/capture/upload visual intake (camera/photo library or mobile browser capture), list
    captures/rounds, view/compare proof, add comments;
  - human review actions: approve/reject review decisions where allowed, confirm visual proof,
    STOP/cancel with reason, retry/queue only if permitted by role/scopes;
  - theme/preferences/localization sync;
  - future Brief read/light editing only after P8-01/P8-02 contracts exist.
- **Out of scope:** Atrium Ops (technical admin dashboard — stays web/admin-only; mobile clients
  must not call `/api/v1/ops/**`, `/ops`, admin token/session management or audit admin views);
  worker/agent protocol (`/api/v1/worker/**` is machine-only); MCP; mobile framework selection;
  implementation of any endpoint or mobile code.
- **Method:** contract/security review against the thin-client use cases above. Compatibility is
  assessed against `docs/CONTRACTS.md` §5.2: within `/api/v1` only additive changes (new
  endpoints, optional request fields, response fields, event types, typed error codes, optional
  scopes); response/event enums are open for clients; request DTOs are strict; breaking changes
  require `/api/v2`. ADR-003 defers mobile device login to a later extension (not a retrofit) and
  ADR-008 keeps mobile as a later thin client over the same API.

## 2. Auth/session compatibility review

### 2.1 What exists in v1

- **Browser/desktop webview sessions (cookie + CSRF):** `atrium_session` opaque cookie
  `HttpOnly; Secure; SameSite=Lax; Path=/` (host-only) stored hashed server-side; `atrium_csrf`
  readable cookie plus matching `X-CSRF-Token` header required on every unsafe cookie method
  (including login/logout), with Origin/Sec-Fetch-Site validation. Sessions rotate on login/
  privilege/password change, have absolute TTL 7 days and idle timeout 24 hours by default, and
  are revocable. Endpoints: `GET /api/v1/auth/session` (and `/auth/me`), `POST /api/v1/auth/login`,
  `POST /api/v1/auth/logout`, `POST /api/v1/auth/change-password` (`/auth/password/change`),
  invite/reset acceptance, forgot/reset. Login is rate-limited (5 failures/15 min per account and
  per IP defaults).
- **Personal access tokens (PAT, Bearer):** `Authorization: Bearer atr_pat_...`; shown once;
  stored hashed; explicit `scopes`, `project_ids` allowlist (empty = no projects), `read_only`,
  optional `expires_at`, `last_used_at`, `revoked_at`; rotation revokes old token atomically;
  revocation immediate. PAT management endpoints exist at `/api/v1/tokens` and `/api/v1/me/tokens`
  (list/create/rotate/revoke); creating/managing PATs requires a session/`token:manage`-capable
  actor, never an agent token. Baseline scopes include `project:read`/`write`, `task:read`/
  `write`/`queue`/`review`, `run:read`/`write`/`cancel`, `artifact:read`/`write`, `capture:read`/
  `write`, `design:read`/`write`/`decide`, `knowledge:read`/`propose`, `events:read`, plus Ops/
  worker scopes. A read-only PAT is rejected for every mutating route even with write scopes;
  agent tokens (`atr_agt_`) are restricted to `/api/v1/worker/*`; cookies are never accepted
  there. Tokens never appear in URLs/query strings/fragments or are logged.
- **Error semantics:** 401 for missing/expired/revoked credentials, 404 when the resource is
  unknown or the actor lacks project membership, 403 `forbidden` for missing project role, 403
  `insufficient_scope` for missing scope/read-only/wrong token type, 429 `rate_limited` with
  `Retry-After`; typed error envelope in `docs/api/errors.schema.json`.

### 2.2 Fit for native mobile clients

- Cookie+CSRF is designed for same-origin browser/webview flows; native HTTP clients do not have
  a browser cookie jar/CSRF double-submit lifecycle, and embed WebView login only as a fallback
  is not a clean mobile API session model. CSRF is irrelevant to Bearer clients (Bearer requests
  never need CSRF); CORS is a browser constraint and irrelevant to native sockets, though server
  Origin/CSRF checks still apply to cookie routes.
- PAT Bearer works today for a thin client and is the realistic **interim** credential (scoped,
  read-only option, project allowlist, expiry, rotation, revocation). However, asking users to
  paste a PAT is not acceptable final UX: PATs are long-lived secrets, have no per-device
  session/refresh-rotation semantics, and PAT creation itself needs another authenticated
  session/token. Storing a PAT in OS secure storage (iOS Keychain / Android Keystore with
  appropriate accessibility/biometric policy) is acceptable only as an interim/developer mode;
  never `localStorage`, plain preferences, logs or analytics.
- **Recommendation (future additive extension, not v2):** device login via OAuth 2.0
  authorization-code + PKCE (or device authorization flow) and/or OIDC, issuing short-lived
  access tokens + rotating refresh tokens bound to a device record. Add device metadata/name/
  platform, per-device scopes/project allowlist, last-seen, rotation/reuse detection, and
  immediate revocation via Ops/admin (extend existing token/session revocation model). Keep PAT
  Bearer endpoints alive unchanged for CLI/scripts/extension; new auth endpoints/scopes are
  additive v1-compatible contracts, and mobile sessions do not replace cookie sessions.
  - Access tokens in memory + OS secure storage for refresh tokens (Keychain/Keystore); refresh
    over TLS only; no tokens in deep links/URLs/logs/notifications; logout and remote revocation
    clear local tokens/caches; optional biometric gate for reopening app.
  - TLS is terminated at the owner's reverse proxy (`HttpOnly; Secure` cookies require HTTPS);
    native clients should enforce HTTPS with standard certificate validation. Certificate pinning
    is an open security decision (rotation/operational risk); do not hard-code pins without an
    owner/security review and rotation plan.
  - Rate limits (login failures, token auth failures, upload rates, MCP) return typed
    `rate_limited` + `Retry-After`; mobile clients should back off and honor `retryable`.

## 3. Endpoint, realtime, upload and notification coverage matrix

Legend: **Reusable** = existing v1 contract fits with additive v1 rules; **Gap** = missing or
mobile-awkward; **Future additive** = recommended additive work, not required for v2.

### 3.1 Read models and review actions

| Mobile flow | Existing v1 endpoints / contracts | Assessment / gaps |
|---|---|---|
| Session/profile/projects | `GET /api/v1/auth/session`, `/auth/me`; `GET /api/v1/projects`; `/projects/{project_id}`; `/me/preferences` (`preferences.rs`) | Reusable. `available_projects`/project status included; role/scope checks server-side. Projects list uses cursor pagination (`limit` default 50 max 200, opaque `cursor`). |
| Board, tasks, goals, needs-attention, metrics | `GET /api/v1/projects/{project_id}/board`; `GET /api/v1/projects/{project_id}/tasks` (status/kind/parent/priority/q/sort filters, cursor); `GET /api/v1/tasks/{task_id}`; `/tasks/{task_id}/children`; `/projects/{project_id}/needs-attention`; `/projects/{project_id}/metrics` | Reusable but board/metrics snapshots are full projections; no dedicated lightweight mobile summary/list projection. Use REST snapshots + cursor filtering; consider additive summary endpoint only if payload size proves problematic. Task detail returns bounded redacted fields, not raw prompts/logs. |
| Runs/evidence/review | `GET /api/v1/tasks/{task_id}/runs`; `GET /api/v1/runs/{run_id}`; `/runs/{run_id}/evidence`; `/runs/{run_id}/events`; `POST /api/v1/runs/{run_id}/review`; review decisions require `task:review`/role and optimistic concurrency where documented | Reusable. Run events/logs are paginated API; artifacts/evidence are metadata + access-checked artifact downloads. Large diffs/logs are artifacts; mobile should fetch summaries and download evidence on demand. |
| Human actions (queue/cancel/STOP/confirm/review) | `POST /tasks/{task_id}/queue|cancel|stop|confirm|feedback|unblock|split`; `POST /runs/{run_id}/review|cancel`; visual proof compare `/tasks/{task_id}/visual/compare`; confirm/STOP semantics in `visual.rs`; role + PAT scope + CSRF rules | Reusable. STOP requires a human reason (≤1000 chars redacted); confirm is visual acknowledgement only (never automerge); review/queue/cancel mutations require appropriate scopes/roles and reject read-only PATs. Mobile must respect typed conflicts (`revision_conflict`, `conflict`, `forbidden`, `insufficient_scope`) and show consequences. |
| Comments | `GET/POST /tasks/{task_id}/comments`, `/runs/{run_id}/comments`, `/captures/{capture_id}/comments`, `/rounds/{round_id}/comments`; `PATCH/DELETE /comments/{comment_id}`; body ≤4000 chars | Reusable; plain-text rendered as text, mentions/redaction server-side. |
| Knowledge/design read | `GET /projects/{project_id}/knowledge` + `/knowledge/active` + `/knowledge/proposals` + detail/history; design studies/variants/previews endpoints under `/projects/{project_id}/design/**` | Read endpoints are reusable for read-only mobile views. Proposed knowledge must not be rendered as active; previews are sandboxed/CSP/access-checked, not arbitrary HTML in a native WebView. Design decisions are human-only and account/session authenticated (or PAT `design:decide` where permitted); mobile should only offer them if scope/role granted. |
| Preferences/theme/localization | `GET/PUT /api/v1/me/preferences`: schema version 1, `theme_id`, `accent_override`, `density`, `locale` (`en`/`cs`), `layout`, `custom_themes` (≤12, strict token/theme validation), `revision` + `ETag`/`If-Match` | Reusable. Full-replacement PUT with revision works for mobile settings sync; read-only PAT may GET, write needs non-read-only PAT/session. Store cached theme locally for startup/offline per design system; server remains authority. Error messages are English; mobile must localize using typed error `code` (EN/CS catalogs currently live in client packages, not a server JSON catalog). |
| Brief read/light editing | P8-01/P8-02 specs describe additive `/api/v1/briefs...` documents/revisions/links/review, but **no Brief contracts/routes are present in the baseline OpenAPI/router reviewed here** | Gap/not available. Do not design mobile Brief UI against speculative fields. Follow-up after P8-01/P8-02 contracts are committed and additive; read-only summary first, light editing only with optimistic concurrency, strict validation/sanitized markdown/sketch caps and same ACL/404 rules. |

### 3.2 Realtime and notifications

| Flow | Existing v1 | Assessment / gaps |
|---|---|---|
| Event stream | `GET /api/v1/events` and `GET /api/v1/projects/{project_id}/events` (SSE `text/event-stream`, `id: <seq>`, `event: <type>`, `data: <Envelope JSON>`, `retry: 3000`, 15 s keepalive comments); filters `project_id`, `task_id`, `run_id`, `event_type`, `last_event_id`/`after_seq`; `Last-Event-ID` header; persisted envelope in `docs/api/events.schema.json` with `stream.reset` snapshot-required semantics | Reusable over native streaming HTTP with `Authorization: Bearer` (do not put tokens in EventSource URLs). No `GET /api/v1/ws` route is mounted in the current server router (optional WS transport exists only in contracts §4.3); treat SSE as the required v1 transport and do not depend on WS. CONTRACTS §4.1 names an account stream `GET /api/v1/me/events`, but the current router exposes `/api/v1/events` (accessible projects) and project stream; align/add account stream additively before mobile assumes `/me/events`. |
| Background/reconnect | Snapshot-then-stream algorithm: fetch REST snapshot (`X-Atrium-Stream-Seq` where relevant), open SSE with `Last-Event-ID`, buffer, drop `seq <= as_of_seq`, refetch on `stream.reset`/gap/409/410/revocation; events idempotent by `id`/revision | Mobile OSes suspend/kill background sockets and buffer network aggressively; **no SSE in background reliability**. Foreground SSE + foreground/notification-triggered snapshot refresh is the realistic model. Persist last `seq` with cached snapshot (encrypted/app storage) for fast resume; always refetch authoritative snapshot on gap/reset/foreground. Revocation/membership loss closes streams server-side; token refresh/410 must reconnect with current credentials. |
| Notifications read model | `GET /api/v1/me/notifications` (cursor, `unread_only`), `GET /api/v1/me/notifications/unread-count`, `POST /api/v1/me/notifications/{notification_id}/read`, `POST /api/v1/me/notifications/read-all`; `NotificationView` has `kind` (`review_ready`, `needs_attention`, `agent_finished`, `proof_ready`, `comment_reply`, `design_decision_pending`, `capture_created`, `system`), bounded redacted title/summary, project/task/run/round/capture ids, timestamps | Reusable in-app notification center; own-account only; unknown kinds/enum values must be tolerated (open enums). |
| Push delivery (APNs/FCM) | **Not present in v2**: no push token registration endpoint, no device table, no APNs/FCM adapter, no delivery worker/service, no push secrets/config | **Gap/future additive**: add server-side push delivery service (provider adapters; secrets in owner secret store, never repo/mobile payload), additive authenticated endpoints to register/update/delete device push tokens (Bound to account/device session, per-device revocation, platform, token rotation/failure cleanup), notification delivery preferences/quiet hours, and bounded redacted push payloads containing IDs + generic title/summary (no secrets/raw logs/tokens, no capability URLs). Push tap should open app and fetch authoritative REST snapshot; push is wake-up hint, not source of truth. Open questions: FCM/APNs credentials & hosting, self-hosted FCM relay, privacy/store disclosures, multi-device fan-out/dedupe, delivery receipts/retries. |

### 3.3 Capture/upload/visual intake and proof

| Flow | Existing v1 | Assessment / gaps |
|---|---|---|
| Capture upload init | `POST /api/v1/projects/{project_id}/captures/uploads` body `UploadInitRequest` (`kind`, `source` extension/desktop, `declared_size_bytes`) returns `UploadInitResponse`: server caps (metadata/image/video/trace byte caps, max dimension/pixels/duration/fps/frame_count, max annotations, text chars, trace entries, allowed MIME list, multipart part names) and `capture:write` auth | `uploads` is **limits capability discovery only**, not a resumable/chunked upload session. Reusable for client-side preflight/caps; mobile should call it before capture upload to enforce/communicate limits. `source` `agent_proof` is rejected here (worker proof route only). |
| Capture upload | `POST /api/v1/projects/{project_id}/captures` multipart/form-data parts: `metadata` (strict JSON `CaptureUploadMetadata`, schema_version 1, kind, source, url?, page_title?, viewport, media input width/height/duration/fps/frame_count, annotations, summary?, task_id?, run_id?, round_kind intake/revision, source_client?), `media` (PNG/JPEG/WebP or MP4/WebM), optional `trace` JSON; **metadata part must be sent first**; server sniffs MIME, magic bytes, bounds caps, envelope size limits, rate limits (visual uploads default 120/hour), requires `capture:write`, supports `Idempotency-Key` | Reusable for single-request intake images/video within caps; gap for mobile: **no streaming/resumable/chunked upload session or parts/status endpoint**, no server-side upload progress/background continuation, no direct-to-object-store signed multipart (and capability URLs are deliberately disallowed). Large video (up to 500 MiB cap) over mobile networks may exceed HTTP timeouts/memory if buffered; clients should prefer images/short clips, stream multipart without buffering whole file where possible, retry idempotently with `Idempotency-Key`; accept interruption risk until additive resumable uploads exist. |
| Capture→task/attach/rounds | `POST /captures/{capture_id}/task` (`CreateTaskFromCaptureRequest`; defaults `visual_task` Backlog; optional additive `queue: true` atomically moves it to Ready and enqueues `run_task`, requiring `task:queue`; `design_study` also creates the Design Studio study + draft round), `POST /captures/{capture_id}/attach` (existing task, same project), `GET/POST /tasks/{task_id}/rounds` (`CreateRoundRequest`, intake/revision), `GET /rounds/{round_id}`, `GET /captures/{capture_id}`, `GET /projects/{project_id}/captures` (filters), `GET /captures/{capture_id}/derivations` | Reusable. Proof rounds (`kind: proof`) are **worker-only** via `/api/v1/worker/runs/{run_id}/proof-rounds`; mobile human clients can create intake/revision rounds/captures/comments but not submit proof rounds as a worker. Keep project isolation (404) and task:write/capture:write checks. |
| Annotation schema | Capture schema v1 in `docs/api/capture.v1.schema.json` and `docs/CONTRACTS.md` §8: normalized `[0,1]` shape geometries (rectangle/ellipse/arrow/freehand/pin), style (`color` `#RRGGBB`, normalized `stroke_width` fraction of min dimension, opacity), optional `time` (`at_ms` or `start_ms`/`end_ms` for video), plain-text `note` ≤4000 chars, pins 1..n in creation order, max annotations/points, strict `deny_unknown_fields` shapes | Reusable schema; `packages/annotations` is TypeScript for browser/desktop and not usable directly from native iOS/Android. Future mobile should port/validate geometry/rules from the committed JSON Schema/contracts (keep one shared thinking: server remains authoritative validator; client clamps drags and validates before upload). Never render notes as HTML. Video annotations require timecodes within `duration_ms`. Trace scrubbing/caps are server-side; mobile trace capture is out of initial scope. |
| Visual proof/review | `GET /tasks/{task_id}/visual/compare` (`ProofCompareSummaryView`), `POST /tasks/{task_id}/confirm`, `POST /tasks/{task_id}/stop`; proof artifacts accessible via artifact endpoints; confirmations are acknowledgement-only, never merge approval | Reusable read/confirm/STOP; artifact media playback gap (see next row). |
| Derived media | `GET /captures/{capture_id}/derivations` and round derivation summaries; current server returns honest `unavailable`/`derivation_not_configured` status for thumbnail/annotated PNG/contact sheet/frame jobs when no media pipeline is configured | Gap/blocked: mobile cannot rely on server thumbnails/contact sheets/frames yet. Client can render annotations locally/poll source media; derived jobs are a future owner/worker pipeline task (not something mobile should fake). |

### 3.4 Artifacts, media playback and downloads

- `GET /api/v1/artifacts/{artifact_id}` (plus `/metadata`, `/restore`, `/retention`, project/run
  uploads under `/projects/{project_id}/artifacts`, `/runs/{run_id}/artifacts`): access-checked
  per project/task/run (404 cross-project), verifies content hash/size, streams bytes with
  `Content-Type`, `Content-Length`, `ETag` (sha256), `Content-Disposition: attachment`,
  `X-Content-Type-Options: nosniff`, `Cross-Origin-Resource-Policy: same-origin`,
  `Content-Security-Policy: default-src 'none'; sandbox`.
- **Gaps for mobile media:** no `Accept-Ranges`/HTTP `Range`/`206 Partial Content` support on
  artifact GET, so video playback/seek and resumable background downloads/large images are
  awkward and may require full-file download; no thumbnail/size-variant endpoint (derived media
  unavailable as above). Response is `attachment` rather than inline, so media viewers need local
  staging after authenticated download. Artifact IDs/hashes are never capability tokens; mobile
  must keep Authorization headers and re-check access; no public/capability URLs.
- **Future additive recommendations:** add optional `Range`/`206` + `Accept-Ranges`/`Content-Range`
  handling to artifact download (same auth/ACL, still no capability URLs), optional safe inline
  content disposition for allowlisted media with CSP/nosniff, `If-None-Match`/ETag caching, and
  additive thumbnail/preview endpoints backed by the derived media pipeline with the same
  access-checked IDs. Do not change existing full-download behavior.

### 3.5 Cross-cutting contracts

- **Pagination/filtering/sorting:** cursor-only keyset pagination (`limit` default 50 max 200,
  opaque base64url `cursor`, filter/sort-bound; `next_cursor` iff `has_more`); unknown query
  params return 400. Mobile clients must not offset-paginate or derive counts by scanning pages;
  use dedicated summary/board/needs-attention/count endpoints. Cached pages can be refreshed by
  snapshot/event.
- **Concurrency/idempotency:** optimistic `revision` + `ETag`/`If-Match` (or `expected_revision`)
  on mutable resources; `409 revision_conflict`; `Idempotency-Key` on non-idempotent mutations
  (24 h per actor+route+key replay, `409 idempotency_conflict` on body change). Mobile retries/
  offline queue should carry idempotency keys and handle 409 by refetching authoritative state.
- **Payload caps/rate limits:** typed `413 payload_too_large`/`415 unsupported_media_type`,
  `429 rate_limited` + `Retry-After`; upload caps as above; request body caps server-configured.
  Mobile should request caps, compress/resize images locally within limits (never lie about
  dimensions/MIME; server sniffs), and back off.
- **Versioning/open enums:** `/api/v1` additive-only; response/event enums open (tolerate unknown
  values with generic fallback, e.g. new task status/kind/notification/error codes); request
  DTOs strict. Clients ignore unknown response/event fields. New error codes fallback to HTTP
  status. IDs opaque UUIDv7 strings (never parse/order by bytes); timestamps UTC RFC 3339 ms with
  `server_time` clock skew guidance; durations integer ms; costs micro-units where applicable.
- **Localization/accessibility:** server error `message` is English and not for UI; localize by
  `code`/`path`. UI catalogs EN/CS exist in client packages (desktop/extension); no shared mobile
  catalog yet. Future mobile should port EN/CS copy, support RTL/locale fallback only if decided,
  dynamic type/contrast/tokens if web-based, and accessibility labels.
- **Deep links:** desktop uses validated `atrium://open?window=...` links (scheme/action
  allowlisted; tokens never in links). No mobile universal links/Android App Links route contract
  exists in v2. Future mobile deep links should resolve to app routes + resource IDs and then
  authenticate/fetch via API; never embed credentials or capability URLs; validate incoming links.

## 4. API compatibility assessment (CONTRACTS §5.2)

### 4.1 Reusable without breaking v1

REST JSON (snake_case, error envelope, cursor pagination, optimistic concurrency, idempotency
keys), Bearer PAT auth with project allowlists/read-only/expiry/revocation, SSE envelope/resume/
`stream.reset` semantics over streaming fetch, capture/annotation schema v1, notifications REST
read model, preferences/theme sync, task/run/review/comment/STOP/confirm/visual compare routes,
typed scopes/roles and 401/403/404 policy are all compatible with a mobile client as additive
consumers. No wire/schema/code changes are made by this spike.

### 4.2 Recommended future additive work (not v2 requirements)

All items below are **future additive v1 work** (or a future phase), explicitly not required for
v2 and not to be invented in contracts before design/security approval:

1. **Device auth/mobile sessions:** additive device authorization/OIDC authorization-code+PKCE
   endpoints and scopes, short-lived access + rotating refresh tokens bound to device records,
   per-device project allowlist/scopes, device list/revoke (Ops/admin), audit events. Keep PAT and
   cookie flows unchanged; no mobile session retrofit into existing cookie/CSRF routes.
2. **Resumable/chunked upload sessions:** additive endpoints to create an upload session, declare
   metadata/parts, upload resumable/streamed chunks with per-part hashes, query status, complete/
   cancel with idempotency and expiry/cleanup/rate caps; keep existing multipart capture/artifact
   upload endpoints intact. Add background-upload guidance (client-side OS background URLSession/
   WorkManager), hash verification per part, server-side quota/abuse limits. Consider artifact
   upload resumability similarly.
3. **Push notification infrastructure:** server-side notification delivery service with pluggable
   APNs/FCM adapters; additive authenticated device-token registration/update/revocation endpoints
   keyed to account/device; preferences/quiet hours; redacted bounded payloads (IDs + generic
   notice, no secrets/bodies/capability URLs); observability/alerts for delivery failures; owner
   secrets management and privacy/store disclosures. Push is a wake hint; REST stays authoritative.
4. **Media streaming/derived variants:** HTTP `Range`/`206` support on artifact download with
   existing ACL/auth, optional safe inline serving for allowlisted media, ETag/`If-None-Match`,
   additive thumbnail/preview endpoints and the derived media pipeline (currently
   `derivation_not_configured`) so mobile avoids downloading 500 MiB videos or rendering
   annotation overlays without previews.
5. **Realtime contract alignment/optional transport:** add the CONTRACTS §4.1 account stream route
   (`/api/v1/me/events`) or document `/api/v1/events` as the account/visible-project stream; only
   mount `/api/v1/ws` if pursued, with identical envelope/resume semantics (mobile can stay SSE).
6. **Lightweight read projections (only if measured necessary):** additive mobile-friendly task/
   project summary/list projections or optional `include`/field selection preserving existing
   endpoints and responses; never tighten or change current DTOs. Board/needs-attention/metrics
   snapshots already avoid client-side count scanning.
7. **Brief read/light editing (after P8-01/P8-02):** expose additive Brief list/detail/revision/
   review endpoints only once committed contracts exist; mobile read-only first, light editing
   only with optimistic concurrency, strict sanitized markdown/sketch bounds, ACL 404 isolation,
   and no knowledge auto-activation.
8. **Mobile error/localization/deep-link helpers:** optionally publish shared EN/CS message key
   catalog JSON for error codes/actions; additive deep-link route documentation/validation once
   the app scheme/links are chosen.

### 4.3 Breaking changes to avoid until `/api/v2`

- Do not remove/rename/retype fields, make optional request fields required, tighten validation
  on previously valid requests, change response/event enum values to closed sets, or change
  status/error semantics without `/api/v2`. Do not remove cookie+CSRF or PAT flows/endpoints. Do
  not change `/api/v1` paths, ID format (opaque UUIDv7), timestamps/casing/pagination cursor
  semantics, error envelope/request_id rules, or SSE `id`/`seq`/`Last-Event-ID`/`stream.reset`
  semantics. Do not change capture/annotation schema v1 coordinates/shapes or make client-supplied
  MIME/dimensions trusted. Do not add capability/token-in-query URLs, expose Ops/admin endpoints
  to mobile/PAT scopes without review, weaken TLS/certificate handling, or make WebSocket mandatory.
  Do not add mobile assumptions (push delivery, background uploads, OIDC) to v2 as if they exist;
  they are future extensions.

## 5. Offline/background, security and privacy considerations

- **Offline/cache strategy:** REST snapshots + ETags + `server_time`/stream head `seq`; cache
  project/task/run summaries and notification/needs-attention read models in app-private storage
  (encrypted/preferences protected by OS data protection; tokens only in Keychain/Keystore), plus
  cached theme for startup. Treat cache as stale until refreshed; never use cache to authorize or
  infer hidden projects; clear on logout/revocation. Offline drafts (capture annotation/comment/
  task draft) stay local with client-generated draft IDs until upload; retry with
  `Idempotency-Key`; conflicts resolve by refetching server snapshot; background sync is best
  effort and must show honest pending/failed state. Do not assume background sockets/SSE survive.
- **Capture privacy:** mobile camera/photo uploads may contain PII/sensitive screens; server
  redacts traces/text artifacts but not pixels. Show explicit capture/share consent, redaction
  tools where available, bounded local retention, no uploads over plain HTTP, no auto-upload
  without user action; access-controlled artifacts only (no public/capability links); follow
  store privacy disclosures for photos/camera/microphone/screen recording (recording explicit
  user action/caps).
- **Token storage/secrets:** OS Keychain/Keystore only for PAT/interim or future refresh tokens;
  access tokens short-lived/in memory; no secrets in logs, screenshots, clipboard or backups;
  biometric/device-passcode protection optional; remote revoke/logout clears tokens/caches and
  re-checks on 401/403. PAT scopes should be least privilege (read-only unless actions needed);
  never store owner/admin PATs in a mobile app for normal user flows; admin/Ops stays web.
- **Background constraints:** iOS/Android background execution/network scheduling is OS-
  controlled; reliable notifications require push infrastructure (future APNs/FCM), not a
  persistent SSE socket. Foreground resume performs snapshot reconciliation; push taps route to
  app screens using IDs only. Battery/data usage: avoid polling loops; honor Retry-After and SSE
  keepalive/reconnect backoff.
- **Open security/privacy decisions:** OIDC provider/device flow choice, certificate pinning/TLS
  policy, token/refresh lifetime/rotation, biometric gate, push provider credential hosting/self-
  hosted options, store privacy/data-safety declarations, offline cache encryption/retention,
  deep-link hijacking protections, and mobile framework/OS minimum versions (out of scope here).

## 6. Recommended follow-up task candidates (post-v2 / future phases)

Priorities are indicative for owner planning; none is part of v2 or this spike.

| Candidate | Priority | Risks/notes |
|---|---|---|
| Mobile auth/device sessions (OIDC/device code+PKCE, refresh rotation, device list/revoke, Ops audit) | High (blocker for real mobile app) | Security review, token storage/per-device revocation, additive scopes/endpoints, no PAT-entry UX; owner provider/issuer decision. |
| Push notification delivery service + device token registration + preferences | High (blocker for background notifications) | APNs/FCM credentials/secret store, privacy/store policies, delivery observability, payload redaction, dedupe/multi-device. |
| Resumable/chunked upload sessions + background transfer guidance + derived media pipeline (thumbnails/contact sheets/frames) | High for capture-heavy mobile use | Server storage/quota/cleanup/idempotency, hash verification, bandwidth/battery, job/config/ops; client background limitations. |
| Artifact `Range`/streaming, ETag caching and safe thumbnails/preview endpoints | Medium | Preserve ACL/404/no capability URLs/CSP; avoid breaking existing download behavior. |
| Realtime contract alignment (`/me/events` or documented account stream) and optional WS decision | Medium | Must stay additive/identical envelope semantics; mobile can use SSE/streaming fetch meanwhile. |
| Lightweight mobile read projections / Brief read endpoints after P8-01/P8-02 | Medium/Later | Only if payload measurements justify; keep additive, open enums, optimistic concurrency, sanitized Brief payloads. |
| Shared EN/CS error/action catalog and deep-link route conventions | Medium/Later | Avoid token/capability URLs; app link validation; localization completeness tests. |
| Mobile app implementation (framework choice, UI, capture/annotation port, store packaging) | Future product decision | Out of scope for spike; port `packages/annotations` rules from JSON schema/contracts; needs auth/push/upload tasks above. |

## 7. Review/evidence checklist and sign-off

- [x] Scope/method and non-goals documented; Ops explicitly web/admin-only.
- [x] Auth/session assessment completed (cookie+CSRF vs PAT Bearer; interim PAT vs future device
      login/OIDC/PKCE, OS secure storage, refresh/revocation/device scopes; CSRF/CORS notes).
- [x] Endpoint coverage matrix checks project/task/run/review/evidence/metrics, comments,
      capture upload/intake/rounds/annotations/proof, artifacts/media, notifications/needs-
      attention, preferences/theme/localization, Brief status and Ops exclusion.
- [x] Realtime SSE/WS background limitations, resume/reset semantics and missing account stream /
      WS route alignment documented; push notification gap + additive delivery recommendation.
- [x] Upload/resumable/chunked/background constraints, capture schema portability, derived media
      gap and artifact Range/thumbnail gaps documented.
- [x] API compatibility assessed against `docs/CONTRACTS.md` §5.2: additive recommendations
      labeled future work; breaking constraints listed; no speculative v1 fields added.
- [x] Risks/open questions and follow-up candidates listed with priorities.
- [x] No code/wire/schema changes in this spike — document-only change under `docs/mobile/**`
      (`atrium-cli contracts check` / generated schemas unchanged; no `crates/**`, `apps/**`,
      `docs/api/**` edits).
- [ ] Reviewer sign-off (frontend/desktop + server/contracts + security as needed):
  - Reviewer: ____________________ Date: __________ Decision: approve / changes requested
  - Notes:
- [ ] Re-review triggers: contract regeneration (`docs/api/*` drift), auth/token model changes,
  capture schema/annotation changes, new SSE/WS account routes, push/resumable-upload/media
  endpoints, P8-01/P8-02 Brief contracts landing, or any `/api/v2` proposal.
