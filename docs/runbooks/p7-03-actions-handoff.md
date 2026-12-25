# P7-03 handoff — Ops actions API/UI, P2-08 deployment and contracts notes

This handoff is for P7-02 (`apps/ops` UI), P2-08 deployment docs and the orchestrator integration.
No files under `apps/ops` were modified by P7-03.

## 1. Server API (all under `/api/v1/ops`)

Auth: global `owner`/`admin` session (cookie + CSRF for POST) or owner/admin-owned PAT with
`ops:action` (mutations) or `ops:read` (GET loops); `ops:admin` remains accepted; read-only PATs
are denied mutations (`insufficient_scope`), agent tokens are denied (`insufficient_scope`),
non-admin accounts get `403 forbidden`, unauthenticated requests get `401 auth_required`. Every
mutation requires JSON body with typed `reason_code` plus optional bounded `note` (max 500 chars,
no control characters); unknown fields are rejected (`400 malformed_request`), invalid notes return
`422 validation_failed`. Optional `Idempotency-Key` (1..=200 printable chars) replays the first
200 response verbatim with `X-Atrium-Idempotent-Replay: true`; same key + different body returns
`409 idempotency_conflict`. Successful actions write redacted `audit_events` and an
`ops.action_performed` realtime event in the same transaction.

| Method + path | Body | Response | Audit key |
|---|---|---|---|
| `GET /api/v1/ops/loops?limit=&cursor=` | — | `OpsLoopListView` | — |
| `POST /api/v1/ops/actions/loops/{project_id}/pause` | `OpsLoopActionRequest` | `OpsLoopActionResponse` | `ops.loop_paused` |
| `POST /api/v1/ops/actions/loops/{project_id}/resume` | `OpsLoopActionRequest` | `OpsLoopActionResponse` | `ops.loop_resumed` |
| `POST /api/v1/ops/actions/loops/{project_id}/drain` | `OpsLoopActionRequest` | `OpsLoopActionResponse` | `ops.loop_drained` |
| `POST /api/v1/ops/actions/runs/{run_id}/recover` | `OpsRunActionRequest` | `OpsRunActionResponse` | `ops.run_recovered` |
| `POST /api/v1/ops/actions/runs/{run_id}/retry` | `OpsRunActionRequest` | `OpsRunActionResponse` | `ops.run_retried` |
| `POST /api/v1/ops/actions/workers/{worker_id}/revoke` | `OpsReasonedActionRequest` | `OpsWorkerRevokeResponse` | `ops.worker_revoked` |
| `POST /api/v1/ops/actions/pat-tokens/{token_id}/revoke` | `OpsReasonedActionRequest` | `OpsPatRevokeResponse` | `ops.pat_revoked` |
| `POST /api/v1/ops/actions/agent-tokens/{token_id}/revoke` | `OpsReasonedActionRequest` | `OpsAgentTokenRevokeResponse` | `ops.agent_token_revoked` |
| `POST /api/v1/ops/actions/sessions/{session_id}/revoke` | `OpsReasonedActionRequest` | `OpsSessionRevokeResponse` | `ops.session_revoked` |
| `POST /api/v1/ops/actions/accounts/{account_id}/sessions/revoke` | `OpsReasonedActionRequest` | `OpsAccountSessionsRevokeResponse` | `ops.account_sessions_revoked` |
| `POST /api/v1/ops/actions/backup/verify` | `OpsReasonedActionRequest` | `OpsBackupVerifyResponse` | `ops.backup_verified` |
| `POST /api/v1/ops/actions/backup/restore-drill-plan` | `OpsReasonedActionRequest` | `OpsRestoreDrillPlanResponse` | `ops.restore_drill_planned` |

Authorization/validation denials for Ops actions are audited as `ops.action_denied` (or
`token.authorization_denied` by token policy for read-only/PAT route violations). Responses and
audit metadata never include token/session hashes, plaintext secrets or filesystem paths.

DTOs live in `crates/atrium-contracts/src/ops_actions.rs` (`OpsActionReasonCode`: `incident`,
`maintenance`, `deploy`, `stuck_lease`, `worker_compromised`, `token_leak`, `session_risk`,
`backup_restore`, `other`; strict `deny_unknown_fields`, `Validate`, `JsonSchema`).
Rust HTTP accepts `force` nowhere: active-lease run recovery is refused `409 conflict` with
`details.reason_code = "active_lease"` (force recovery intentionally not provided in v1). Running
`recover` again on an already-reconciled infrastructure failure returns `replayed: true`;
`retry` on a Ready task with an active queued command returns `replayed: true`. Loop actions on
the target state return `replayed: true` without changing revision. Revokes of already-revoked
targets return `replayed: true` without changing revocation timestamps.

### Semantics to show in UI consequences

- **Loop pause/drain/resume:** pause stops new claims and leaves active leases untouched; drain
  stops new claims and lets active leases finish, emitting one-shot drain completion; resume
  re-enables claims. Archived projects return `409 conflict`. Loop list rows are available via
  `GET /api/v1/ops/loops`.
- **Recover run:** reconciles a stuck active run with an expired/missing lease using P2-01 rules:
  run fails as infrastructure (`lease_expired`), the task's agent attempt is refunded, the
  infrastructure budget is spent, and a fresh command is enqueued when the task returns to Ready.
  A valid active lease is refused `409 conflict` (`active_lease`). Late stale-lease results are
  rejected as before.
- **Retry run:** only terminal failed runs; task must be Blocked/Backlog/Ready; requeues via real
  task/enqueue rules without resetting attempt budgets. Active runs return `409 conflict`
  (`run_active`); non-failed runs `run_not_failed`.
- **Worker revoke:** sets `revoked_at`, status `offline`, revokes bound agent tokens and reports
  active lease count. The worker cannot renew/claim/result immediately; active leases recover
  under P2-01 when expired. UI should tell the operator that associated agent tokens are revoked.
- **Token/session revoke:** immediate on next request (`401 invalid_token` / `401
  session_expired`). Revoking the caller's own current session succeeds and invalidates that
  session immediately afterwards; response flags `revoked_current_session` /
  `includes_current_session`. Revoking all sessions for the admin's own account should use an
  explicit destructive confirm and expect logout on the next request.
- **Backup verify:** returns counts + metadata digest only (`OpsBackupVerifyResponse`); healthy is
  derived from actual P4-01 verification (never a fake "backup succeeded" state). Restore drill
  plan explains disposable DB/artifact root drill and owner-approval requirement for live restore.

## 2. P7-02 action UI handoff (`apps/ops/src/features/actions/**`)

P7-02 owns the Ops shell/tables/selection hooks. Suggested components under
`apps/ops/src/features/actions/` (all strings from EN/CS catalogs, semantic tokens only, focus
trap/return, destructive confirm via `packages/ui` Dialog/Confirm, disabled/loading/error states,
conflict display from error envelope code/details, refresh + toast on success):

```tsx
// apps/ops/src/features/actions/ReasonedActionDialog.tsx (snippet for P7-02 to adapt)
import { useState } from "react";
import { Dialog, DialogContent, DialogFooter, Button, Select, Textarea } from "@atrium/ui";

export type OpsActionReasonCode =
  | "incident" | "maintenance" | "deploy" | "stuck_lease" | "worker_compromised"
  | "token_leak" | "session_risk" | "backup_restore" | "other";

export interface ReasonedActionDialogProps {
  open: boolean;
  title: string;            // localized, e.g. "Pause project loop?"
  consequence: string;      // localized typed consequence text
  confirmLabel: string;     // destructive label
  destructive?: boolean;
  requiresReason?: OpsActionReasonCode; // optional fixed reason; otherwise Select
  busy: boolean;
  onCancel: () => void;
  onSubmit: (body: { reason_code: OpsActionReasonCode; note?: string }) => void;
}

export function ReasonedActionDialog(props: ReasonedActionDialogProps) {
  const [reason, setReason] = useState<OpsActionReasonCode>("incident");
  const [note, setNote] = useState("");
  const effectiveReason = props.requiresReason ?? reason;
  return (
    <Dialog open={props.open} onOpenChange={(open) => !open && props.onCancel()}>
      <DialogContent aria-describedby="ops-action-consequence">
        <h2 className="atrium-dialog-title">{props.title}</h2>
        <p id="ops-action-consequence" className="atrium-text-muted">{props.consequence}</p>
        {!props.requiresReason && (
          <label className="atrium-field">
            <span>{/* localized "Reason" */}Reason</span>
            <Select value={reason} onValueChange={(v) => setReason(v as OpsActionReasonCode)}>
              {/* options for OpsActionReasonCode; localized labels */}
            </Select>
          </label>
        )}
        <label className="atrium-field">
          <span>{/* localized "Note (optional)" */}Note (optional)</span>
          <Textarea
            value={note}
            maxLength={500}
            onChange={(e) => setNote(e.target.value)}
            aria-describedby="ops-action-note-hint"
          />
          <span id="ops-action-note-hint" className="atrium-text-muted">
            {note.length}/500
          </span>
        </label>
        <DialogFooter>
          <Button variant="ghost" onClick={props.onCancel} disabled={props.busy}>
            Cancel
          </Button>
          <Button
            variant={props.destructive ? "destructive" : "primary"}
            disabled={props.busy}
            onClick={() =>
              props.onSubmit({
                reason_code: effectiveReason,
                ...(note.trim() ? { note: note.trim() } : {}),
              })
            }
          >
            {props.confirmLabel}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
```

API client call helper (P7-02 owns shared client; include CSRF header/cookie session, optional
`Idempotency-Key: crypto.randomUUID()` — use UUIDv7 generator if available — and surface
`error.code`/`error.details`):

```ts
export async function postOpsAction<T>(
  path: string,
  body: Record<string, unknown>,
  opts: { csrfToken?: string; idempotencyKey?: string } = {},
): Promise<T> {
  const headers: Record<string, string> = {
    "Content-Type": "application/json",
    Accept: "application/json",
  };
  if (opts.csrfToken) headers["X-CSRF-Token"] = opts.csrfToken;
  if (opts.idempotencyKey) headers["Idempotency-Key"] = opts.idempotencyKey;
  const response = await fetch(path, {
    method: "POST",
    credentials: "same-origin",
    headers,
    body: JSON.stringify(body),
  });
  if (!response.ok) {
    const envelope = await response.json().catch(() => null);
    throw envelope?.error ?? { code: "http_error", message: String(response.status) };
  }
  return (await response.json()) as T;
}
```

Wire-in slots:
- Workers view: `RevokeWorkerDialog` → `POST /api/v1/ops/actions/workers/{worker_id}/revoke`
  (destructive, reason default `worker_compromised` or `incident`, consequence mentions bound
  agent tokens revoked and active leases recovering).
- Queue/run monitor: `RecoverRunDialog` (`stuck_lease`) → `/runs/{run_id}/recover`; `RetryRunDialog`
  → `/runs/{run_id}/retry` (only failed runs; blocked task requires attention note from queue
  rules).
- Overview/loops: `LoopControlButtons` pause/resume/drain → `/actions/loops/{project_id}/{action}`;
  refresh via `GET /api/v1/ops/loops` and realtime `ops.action_performed` event if subscribed.
- Token/session admin views: `RevokeTokenDialog` (PAT/agent token) and `RevokeSessionDialog`
  (single + revoke-all; own-session warning); never display token/session secrets or hashes.
- Storage/backup section: `VerifyBackupButton` → `/actions/backup/verify` shows counts/digest;
  `RestoreDrillPlanDialog` → `/actions/backup/restore-drill-plan` shows disposable-DB steps and
  owner-approval warning for live restores.

## 3. Contracts / P1-05 / OpenAPI notes for orchestrator

- `crates/atrium-contracts/src/scopes.rs`: added additive PAT scope `ops:action` to
  `SCOPE_CATALOG` (alongside existing `ops:read`/`ops:admin`). Update `docs/CONTRACTS.md` §3.2
  scope table / P1-05 catalog docs to mention `ops:action` when convenient (P7-03 ownership
  avoided docs/CONTRACTS.md edits).
- `crates/atrium-contracts/src/ops_actions.rs` DTOs are public via `atrium_contracts::ops_actions`
  but were not added to `schema.rs` OpenAPI export (shared integration file). If the orchestrator
  wants them in `docs/api/openapi.json`, register endpoints/DTOs in `schema.rs` and regenerate with
  `atrium-cli contracts check` workflow; contract tests in `p7_03_contracts.rs` already assert
  `JsonSchema` generation, strictness and fixture round-trips.
- Minimal public queue exposure added in `crates/atrium-server/src/queue/{model,service,mod}.rs`:
  `recover_run_in_tx` (targeted P2-01 recovery) and `revoke_worker_in_tx` (worker revocation +
  bound agent token revocation). Both run inside the caller's transaction so Ops audit/event/
  idempotency commit atomically; `QueueService::recover_expired` remains the periodic sweep.
- Audit action keys are additive custom keys (no edits to `audit/actions.rs` enum): see table in
  §1; `AuditRepository::record_in_tx` redacts metadata including the optional note.

## 4. P2-08 deployment handoff

- `docs/runbooks/backup-restore.md` documents backup contents, verification, restore drill, deploy
  drain/restart sequence, encrypted/restricted backup location, retention and owner-approved live
  restore checklist.
- `deploy/backup/` provides `README.md`, `atrium-backup.env.example`, `backup.sh`,
  `restore-drill.sh` and `restore-live-checklist.md`. They use env vars only, `umask 077`, never
  touch host registry/PATH/WSL config/containers/legacy `agentatrium-db`, and rely on PostgreSQL
  17 client tools (`pg_dump`/`pg_restore`) on `PATH` or `ATRIUM_PG_DUMP`/`ATRIUM_PG_RESTORE`.
- CLI: `atrium-cli ops backup create|verify|restore-drill` (see `atrium-cli --help`). Exit codes:
  `0` success, `2` usage, `3` config/IO, `6` verification failed (report printed), `7` tooling
  blocked. Database URLs are read only from env vars (`--database-url-env`,
  `--admin-database-url-env`); argv URL flags are rejected.
- Live restore and host changes remain manual owner actions; automated restore drills only use
  disposable DBs/temp roots and clean up after themselves.
