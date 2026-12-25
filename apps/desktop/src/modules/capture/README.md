# Capture module (`apps/desktop/src/modules/capture`)

Self-contained **P5-05** Atrium Capture desktop window module. The module owns its EN/CS
catalogs, injectable capture provider/API/storage/queue, annotation editor built on
`@atrium/annotations` schema v1, redaction/offline export and `@atrium/ui` layout. Tokens are
never held in React state, drafts, offline exports or localStorage; production uploads go
through Rust capture commands that resolve the active profile and read the credential from the
P6-01 OS keyring (`BackendState`).

`modules/capture/connection/**` contains the P6-05 pairing/connection UI (`PairingConnection`) and
scoped-PAT client (`createDesktopPairingClient`) over the existing P6-01 proxy + P1-05 token API.
The runtime shell renders it beside the header via `connectionSlot` without rewriting the capture
engine; it shows token-once copy/instructions, active capture-token revoke and the shared draft/
upload status vocabulary.

## Shell mount (P6-05 handoff)

```tsx
import {
  CaptureModule,
  captureRouteDescriptor,
  createTauriCaptureModuleDefaults,
  type CaptureRuntimeContext,
} from "./modules/capture";

// Tauri invoke + active profile id for Rust credential resolution (token stays in Rust).
const defaults = createTauriCaptureModuleDefaults({
  // optional injection for tests: invoke, getProfileId
});

const captureRuntime: CaptureRuntimeContext = {
  authStatus: auth.phase, // loading/authenticated/signed_out/offline/keyring_unavailable/unconfigured
  connection:
    connectionState === "live" || connectionState === "idle" || connectionState === "closed"
      ? "online"
      : connectionState === "reconnecting" || connectionState === "connecting"
        ? "reconnecting"
        : connectionState === "offline"
          ? "offline"
          : "unknown",
  profileId: auth.activeProfileId,
  profileName: auth.profile?.name,
  serverUrl: auth.profile?.server_url,
  keyring: auth.keyring,
  projects: projects.map((p) => ({
    id: p.id,
    name: p.name,
    slug: p.slug,
    archived: p.status === "archived",
  })),
  activeProjectId: selectedProjectId,
};

const discardRecoveryRef = React.useRef<(() => void) | null>(null);
<CaptureModule
  accountId={auth.session?.account.id}
  discardRecoveryRef={discardRecoveryRef}
  provider={defaults.provider}
  api={defaults.api}
  storage={defaults.storage}
  runtime={captureRuntime}
  locale={settings.locale} // "en" | "cs"; module owns its catalogs
  now={runtime.now}
  onOpenTask={({ projectId, taskId }) =>
    runtime.native.windowOpen("hub") /* or deep link to Hub task detail */
  }
  connectionSlot={<PairingStatusSlot />} // P6-05 pairing/connection seam
/>
```

- Route descriptor: `captureRouteDescriptor` (`id: "capture"`, `windowLabel: "capture"`,
  `labelKey: "capture.title"`, `matches("capture") === true`, `component: CaptureModule`).
- Window shell contract: existing Rust `WindowLabel::Capture`/`capture` route
  (`index.html?window=capture`) and `capabilities/capture.json` stay `core:default` only.
  Custom Rust commands do not need extra capability permissions.
- Rust registration (already applied in `src-tauri/src/lib.rs`): `app.manage(capture::CaptureState::new(app_data_dir))`
  and the 17 `capture_*` commands in `tauri::generate_handler!`.
- Deep links/focus: reuse existing `window_open("capture")`; the Capture window is lazily created
  by P6-01 `windows.rs` (`atrium-capture`, 960x680).
- Connection/pairing seam: pass P6-05 pairing UI through `connectionSlot`; connection/auth status
  is read only from `runtime` (`CaptureRuntimeContext`). The module never reads keyring or
  credentials directly.

## Local recovery

Pass the authenticated account ID and a stable profile ID to enable recovery.
Call `discardRecoveryRef.current?.()` only on confirmed discard before navigating.
Closing or signing out flushes pending edits on unmount or `pagehide`; writes are
debounced by 350 ms, so abrupt termination can lose the latest edit.

Recovery uses separate native v1 drafts with a reserved local key derived from
profile, account, server and active project. They are excluded from normal draft
lists, offline exports and retries. Restore opens an unsaved copy with fresh IDs;
save or discard removes its recovery record. This isolates recovery in the UI;
the native files still use the OS user's application data permissions.

## Rust commands / backend seam

`src-tauri/src/capture/**` exposes:

- `capture_capabilities`, `capture_list_sources`, `capture_snapshot` — validated source
  enumeration and frozen PNG snapshot handoff.
- `capture_thumbnail` — bounded (480×270, 512 KiB) live PNG thumbnail for one validated
  screen/window `source_id`; the Capture setup cards poll it while visible and stop on mode/source
  change, unmount or hidden document. Production `SystemCaptureBackend` fails closed
  with `capture_backend_unavailable` (no unsafe native capture API/crate is linked in P5-05);
  `CaptureBackend` accepts a future Windows DXGI/GDI backend or test fakes. `geometry.rs`
  implements multi-monitor/DPI/normalized-region math and is unit-tested.
- `capture_video_start`, `capture_video_stop`, `capture_video_cancel` — explicit consent +
  bounded session state machine (caps 120s/1920x1080/30fps/500 MiB, injectable clock/backend).
  Production `UnavailableVideoBackend` fails closed with `video_capture_unavailable`; the UI
  shows the clear unavailable seam and disables recording.
- `capture_hotkey_status`, `capture_hotkey_register`, `capture_hotkey_unregister` — accelerator
  validation/conflict-safe manager. Production registrar fails closed (`hotkey_unavailable`);
  tray/tray-triggered capture wiring stays with P6-01 (`tray.rs`) and can call
  `window_open("capture")`/`capture_snapshot` later.
- `capture_draft_save`, `capture_draft_load`, `capture_draft_list`, `capture_draft_delete` —
  local draft store under `<app data dir>/capture/drafts/<uuidv7>/{draft.json,media.bin}` with
  strict canonical UUID ids (traversal rejected), symlink rejection, bounded metadata/media
  sizes, PNG/WebM/MP4 magic checks, draft quota, secret redaction before persistence, redacted
  trace JSON, and user-only Unix permissions (`0o700` dirs / `0o600` files). On Windows the
  per-user `%APPDATA%` root ACL is inherited; explicit DACL tightening/verification is a
  documented manual clean-profile smoke follow-up (not faked on Linux).
- `capture_upload` — multipart `metadata` + `media` (+ optional `trace`) upload to
  `POST /api/v1/projects/{project_id}/captures` with `Idempotency-Key`; media/trace caps,
  MIME magic checks, redaction, typed error envelope mapping (401/403/404/409/413/415/429 + 
  `Retry-After`), 401 revocation via P6-01 `handle_revocation`, and no tokens in WebView args
  or errors.
- `capture_intake_create_task`, `capture_intake_attach` — idempotent JSON intake calls to
  `POST /api/v1/captures/{capture_id}/task|attach` with keyring credentials.

Draft ids/offline queue state (`upload_state`, `idempotency_key`, `retry_count`,
`next_attempt_at`, `last_error`, `receipt`) persist across restart; interrupted uploads resume
with the same idempotency key.

The capture editor exposes three actions only: **Save draft** (local), **Create task** and
**Create design study**. Create task uploads the capture, creates an implementation/orchestrator
goal with an auto-derived title and atomically queues it (`queue: true`) so Aria plans the work;
Create design study uploads the capture and starts a standalone study. Successful actions
show **Open task** or **Open design study** directly in the editor.

## Manual screenshot import

The New capture screen can add an existing screenshot through the **Choose screenshot…** file
picker or by pasting from the clipboard with **Ctrl+V** anywhere in Capture. Import accepts
PNG, JPEG and WebP up to 25 MiB, validates magic bytes and dimensions, normalizes JPEG/WebP to
PNG, and opens the result as a normal local screenshot draft ready for annotation, offline
export and upload. Manual import works even when the native screen-capture backend is
unavailable.

## Capture → Design Studio

The editor exposes **Create design study**: the shell injects `createDesignStudy` (wired
to the Studio `POST .../design/studies` auto-start generation API) and `onOpenDesignStudy`. The
study title defaults to the captured page title or the summary for native display captures.
For screenshots the brief includes the bounded summary and page title. A typed
`source_capture` holds the upload receipt's capture and visual round IDs. The server
checks access and adds the selected screenshot's notes to generation. No image, trace
or URL is attached by this action. Start directly in Studio for an independent text study.
The study has no `DesignStudy` backing task. Success shows a primary **Open design study**
deep link (`atrium://open?window=studio&project_id=...&study_id=...`) to the Studio study detail
for human variant review/approval. Failures are localized with idempotent retry keys, and the
section has EN/CS labels plus status/alert regions.

## Local verification

```bash
export PATH="/d/dev/Atrium/.tools/win-x64/node:$PATH"
npm test --prefix apps/desktop -- tests/p5_05_*.test.ts tests/p5_05_*.test.tsx
npm run typecheck --prefix apps/desktop
npm run build --prefix apps/desktop
node packages/tokens/scripts/lint-no-raw-colors.mjs apps/desktop/src/modules/capture apps/desktop/tests/p5_05_*

export PATH="/c/Users/eriki/.cargo/bin:$PATH"
cd apps/desktop/src-tauri && cargo test
```

Real Windows screen capture/recording/hotkey smoke is manual/owner-gated until a native capture
backend is linked; unit/integration tests use injectable backends/fakes and prove fail-closed
behavior and draft/queue/upload/security semantics.
