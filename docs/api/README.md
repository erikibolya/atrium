# Atrium v1 wire artifacts (`docs/api`)

Membership POST and PATCH support `require_task_approval: true`. The granting account
becomes `task_approver_id`. Omission on PATCH preserves the setting. Future submissions
via intake or Capture return `task.status = backlog` even when immediate dispatch was
requested. The designated account uses `POST /api/v1/tasks/{id}/queue` to approve.
Changing membership does not release existing submissions. The project merge policy
is independent of this check.

See [Operator setup](../HEADLESS.cs.md) for project-scoped REST and MCP access.

These files are **generated and committed** from `crates/atrium-contracts` (P1-07). They are the
shared contract artifacts consumed by the server, worker, renderer orchestrator, CLI and desktop
client; clients should consume these schemas rather than inventing parallel TypeScript types.

| File | Contents |
|---|---|
| `openapi.json` | OpenAPI 3.1 HTTP API: `/api/v1` paths, auth schemes, error responses and component schemas |
| `errors.schema.json` | `ApiErrorEnvelope`, `ApiErrorBody`, `ValidationIssue` and the `ErrorCode` registry with HTTP/status metadata |
| `events.schema.json` | Realtime `EventEnvelope`, payload definitions and `x-atrium-event-catalog` |
| `worker-protocol.v1.schema.json` | Worker protocol v1 registration, heartbeat, claim/lease, command, result and event-batch DTOs |
| `renderer-protocol.v1.schema.json` | Renderer adapter protocol v1 NDJSON request/response/manifest/error DTOs |
| `capture.v1.schema.json` | Visual capture, annotation shapes, video timecodes, trace and visual round schema v1 |

## Export and drift check

The export is a pure, deterministic function of the contracts crate (no timestamps, host paths or
filesystem reads). Regenerate:

```bash
cargo run -p atrium-contracts --example export_contracts
```

`cargo test -p atrium-contracts` runs `tests/schema_export.rs`, which fails if any committed file
differs byte-for-byte from `atrium_contracts::schema::export_all()`, if an internal `$ref` does not
resolve, if a `required` array is not sorted, or if host paths/fixture secrets leak into an
artifact.

`atrium-cli contracts export` / `contracts check` (P2-07/CI) can call
`atrium_contracts::schema::export_all()` and `write_all_to()` directly.

## Determinism and compatibility rules

- Schema `$id` URLs are stable: `https://contracts.atrium.local/schemas/v1/<file>`.
- JSON object keys and `required` arrays are sorted; files use LF newlines and end with a newline.
- REST changes within `/api/v1` are additive only (new endpoints, optional fields, response fields,
  event types, error codes, optional scopes). Removing/renaming/retyping fields or tightening
  previously valid requests requires `/api/v2`.
- Event payloads are versioned by `type` + `version` (current `version = 1`); additive optional
  fields stay in the same version. Consumers ignore unknown fields and unknown event types.
- Worker/renderer/capture protocols carry their own integer versions (`protocol_version = 1`,
  `manifest_version = 1`, `schema_version = 1`); breaking changes bump the corresponding version.
- Error codes are additive in v1. `ErrorCode` deserializes unknown codes into `Unknown(String)` so
  clients can fall back to the HTTP status; `protocol_unsupported` maps to HTTP **426**.

## Implementation notes and recorded decisions

These decisions resolve spec details that were ambiguous or inconsistent across P1/P2 task notes;
they are part of the contracts baseline and should be reflected by server/worker implementations.

1. **Source-of-truth mechanism.** DTOs derive `schemars::JsonSchema`; `schema.rs` composes the
   OpenAPI 3.1 document programmatically from those component schemas and the v1 route list instead
   of adding `utoipa` path macros in the server crate. Validated newtypes (UUIDv7 IDs, timestamps,
   `sha256:` hashes, scopes, stream IDs, request IDs) have manual `JsonSchema` implementations.
2. **Envelope field names.** Realtime envelopes follow `docs/CONTRACTS.md` §4.1:
   `id`, `seq`, `stream_id`, `type`, `version`, `project_id` (present, nullable only on
   account/global streams), `occurred_at`, `actor`, optional `resource`, `payload`. The task-spec
   shorthand names (`event_id`, `schema_version`, `created_at`, top-level `task_id`/`run_id`/
   `worker_id`) are not used; `stream_id` + `resource` carry entity linkage. `events.schema.json`
   has `x-atrium-event-catalog` for the full event type registry across task/run/review/worker/
   capture/design/knowledge/budget/audit domains.
3. **Domain enum alignment.** `atrium-core` owns pure rules; contracts mirror its enums with the
   exact same `snake_case` strings and explicit `From`/`Into` conversions (`domain.rs`). Alignment
   tests convert and serialize every core variant. `ProtocolFailureClass` (`infrastructure`/`task`)
   is the worker/renderer wire classification; `task` maps to core `FailureClass::TaskAttributable`.
4. **Scope catalog.** `scopes::SCOPE_CATALOG` follows CONTRACTS §3.2 (`project:read`, `task:write`,
   `run:action`-style singular resource names) and adds additive v1 scopes required by P1/P2 routes
   (`events:read`, granular `worker:heartbeat`/`worker:lease`/`worker:events`/`worker:result`/
   `worker:event`/`worker:execute`). The plural names listed in the P1-05 task note are superseded;
   server/P1-05 code must use the contracts catalog. `<resource>:*` wildcards are accepted for
   known resources; PATs reject `worker:*` scopes and agent tokens accept only `worker:*` scopes.
5. **CSRF/header names.** Constants follow CONTRACTS §3.1: cookie `atrium_session`, CSRF cookie
   `atrium_csrf`, header `X-CSRF-Token` (not the P1-02 note's `X-Atrium-CSRF`).
6. **Worker command kinds.** P2-02 extends `CommandKind` additively with the two-phase
   `run_task` and `merge_run` kinds used by the durable P2-01 queue while retaining the five P1
   CONTRACTS §6.2 kinds (`opencode`, `command`, `git`, `design.render`, `worker.update`).
   `RunTaskPayload` carries task/project/branch/limits/feedback context plus server-rendered agent
   prompt and reviewer template/knowledge citations; `MergeRunPayload` carries redacted repository
   context, task branch, default-branch target (never `main`/`master`), expected base/head commits
   and run attempt. `RunTaskResult` / `MergeRunResult` mirror the typed evidence/failure/conflict
   fields. Command payloads deliberately do not duplicate envelope fields (`task_id`/`run_id`) per
   CONTRACTS §6.2. Lease extension is documented at `/leases/{lease_id}/extend` (CONTRACTS); the
   OpenAPI lists `/leases/{lease_id}/heartbeat` and `/commands/claim` (with `/claim` alias) using
   the same request/response DTOs, and heartbeat responses add advisory intervals and `revoked`.
7. **Optimistic concurrency.** Mutable resource views (`AccountView`, `ProjectView`, `RoleView`,
   `AgentInstanceView`, `TaskView`, `RunView`, `ProjectLoopView`, `DesignStudyView`) carry an
   integer `revision` per CONTRACTS §1.4; PATCH bodies accept optional `expected_revision` as an
   alternative to `If-Match: W/"<revision>"`. P1/P2 storage owners must persist/provide revisions.
8. **Money and usage.** Wire money uses integer micro-units (`cost_micros`) per CONTRACTS §1.3;
   `TokenUsage` is `{input_tokens, output_tokens, cost_micros}` (unreported runtime values use 0).
9. **PATCH nullable fields.** Nullable PATCH fields use a three-state wire encoding (`absent` =
   unchanged, `null` = clear, value = set), implemented through a double-option deserializer so
   explicit `null` is not indistinguishable from omission.
10. **Strictness.** Request/command/config DTOs use `#[serde(deny_unknown_fields)]`; responses,
    events, error envelopes and list items tolerate unknown fields for forward compatibility.
    Capture top-level documents, annotations' nested structs and renderer requests are strict;
    annotation shapes flatten `type` + geometry fields at the top level of each annotation.
11. **Capture nullable fields.** `VisualCapture`/`CaptureMedia` serialize meaningful nullable
    fields as explicit `null` (`task_id`, `run_id`, `duration_ms`, `fps`, `frame_count`,
    `trace_artifact_id`) matching the shared `packages/annotations` fixture conventions.
    Coordinates are validated as finite normalized values in `[0, 1]`; freehand point count is
    capped at `MAX_FREEHAND_POINTS = 4096`; notes/summaries at 4000 characters.
12. **SSE/WS reconnect.** Rules are documented in `events.rs`: `retry: 3000`, `: keepalive` every
    15 s, SSE `id: <seq>` / `event: <type>` / `data: <envelope>` frames, `Last-Event-ID`/`last_seq`
    resume, bounded retention (at least 5 min / 1000 events), `stream.reset` with
    `{reason, snapshot_required: true}` on cursor expiry, and snapshot recovery using `as_of_seq`.
13. **MCP tools.** The current generated registry is [`schemas/mcp-tools.json`](../../schemas/mcp-tools.json).
14. **Run/task status vocabulary.** Wire mirrors track the actual `atrium-core` public enums
    (`RunStatus`: `starting`, `running`, `waiting_for_approval`, `succeeded`, `failed`,
    `cancelled`; `TaskStatus`: `backlog`, `ready`, `running`, `review`, `done`, `blocked`,
    `cancelled`). Earlier prose in the P1-06 task note that listed additional run statuses
    (`verifying`, `awaiting_review`, `completed`, `rejected`, `lost`) is not part of the current
    core/contracts baseline; P2 services use core transitions and map lease loss to the
    infrastructure failure reason rather than inventing a wire status. Review verdicts are
    `approve`/`reject`/`error` in core evidence; human decision DTOs use
    `approve`/`reject`/`request_changes`.
