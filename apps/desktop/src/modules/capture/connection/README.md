# Capture connection & pairing (`apps/desktop/src/modules/capture/connection`)

P6-05 pairing/connection surface for the Atrium Capture window. It is rendered beside the P5-05
Capture header through `CaptureModule`'s `connectionSlot` prop without changing the capture engine.

## Flow (chosen default: scoped PAT via existing P1-05 token API)

1. The signed-in desktop session opens the wizard and selects visible projects (project allowlist).
2. The desktop calls `POST /api/v1/me/tokens` through the P6-01 Rust proxy (`api_request`, CSRF
   handled in Rust) with only `project:read`, `task:read`, `task:write`, `events:read`,
   `artifact:read`, `capture:write`, an explicit project allowlist and `read_only: false`.
   Admin/owner/ops/token/audit/worker scopes and wildcards are rejected client-side and any
   over-broad server response is refused before display.
3. The plaintext PAT is shown once for explicit copy into the extension Connection screen; it is
   held only in React component state, never in logs, URLs, `localStorage`, `sessionStorage` or
   the settings store, and is cleared on close/hide/revoke.
4. Existing capture tokens are listed as safe metadata (name/prefix/scopes/projects/dates) with an
   inline confirmation and immediate `DELETE /api/v1/me/tokens/{id}` revocation.

No new server pairing endpoint, pairing code, contract or migration is added. The extension side
(`apps/extension/src/sidepanel/pairing/**`) requests host permission for the configured origin
only, stores the token only in `chrome.storage.local`, and never logs/echoes it after save.
