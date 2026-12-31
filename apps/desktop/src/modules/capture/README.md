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

// Mount only after native verification. Remount when this identity changes.
const owner = {
  profileId: auth.activeProfileId,
  serverUrl: auth.profile.server_url,
  accountId: auth.session.account.id,
};
const defaults = createTauriCaptureModuleDefaults({ owner });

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
  and the `capture_*` commands in `tauri::generate_handler!`.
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

Recovery uses separate v1 drafts with a reserved local key derived from profile,
account, server and active project. They are excluded from normal draft lists,
offline exports and retries. Restore opens an unsaved copy with fresh IDs;
save or discard removes its recovery record. The editor protects a new capture
immediately and starts saving a recovery copy on the first edit.

## Saving and retrying

- Every save returns a new revision. Updating and deleting require the last
  observed revision. Restore rereads storage. **Save a copy** preserves edits
  on conflict. Offline import always assigns fresh local IDs and upload keys.
  While saving, the editor accepts more edits. When the write finishes, those edits
  remain unsaved on the same local copy. Restoring a draft locks media acquisition.
  If a batch fails, rollback only removes the revisions created by that import.
  Offline bundles are limited to 50 drafts and 96 × 1024 × 1024 JSON characters,
  including media repeated in `annotations.json`. Oversized exports leave drafts intact.
- A window reserves one saved revision before upload. Changing text or the
  destination before transfer cancels the queued send. Editing an in-flight
  or completed capture makes a separate draft. The original keeps its receipt.
- Native code checks the redacted content, media and trace against the reserved
  revision. Its verified receipt survives a failed local write in this process.
  **Retry storage** retries pending writes and failed reads. The 30-second
  handoff limit applies before and after the network request. A stalled upload
  has its own 180-second timeout, including reading the body.
- An interrupted process can replay an upload with its saved key. Task creation
  uses `desktop-task:<capture_id>` so a lost response can be replayed after
  reopening. The server caches the response for 24 hours. After expiry the
  server checks your task links for the capture. If you already created a
  task, check the project. This action cannot queue a second task while that
  link exists. Uploads have a separate key; check for an existing capture
  before resubmitting an uncertain upload outside the 24-hour window.

## Rust commands / backend seam

`src-tauri/src/capture/**` exposes:

- `capture_capabilities`, `capture_list_sources`, `capture_snapshot` — validated source
  enumeration and frozen PNG snapshot handoff.
- `capture_thumbnail` — on Windows, visible setup cards request bounded GDI
  previews (480×270, 512 KiB) only after separate opt-in. The backend rechecks
  source identity and geometry around the read. **Region** also accepts physical
  pixel coordinates by keyboard. Confirm again after a source or mode change.
- Linux lists only the source types offered by the ScreenCast portal. `portal:screen`
  and `portal:window` use unit bounds until the user picks a source. No thumbnails or
  restore tokens are requested. For a screenshot the calling window hides, receives
  one PipeWire frame and returns after the share closes. **Region** crops those same
  pixels locally. Escape discards the preview. Only the crop enters the draft.
- `capture_page_id` establishes the current document for the native adapter.
  `capture_video_start`, `capture_video_finished`, `capture_video_stop` and
  `capture_video_cancel` bind a consented recording to the calling window and session ID.
  Start reserves the session before source selection and rechecks the document
  when the picker returns. Reloading abandons the old session. An unconfirmed
  cancellation keeps restart blocked while cleanup retries the original ID.
  The Linux recorder encodes silent VP8/WebM in an anonymous file (120 s, 1920×1080,
  30 fps, 64 MiB maximum). Its own clock stops capture even when the WebView is
  suspended. Time starts when sharing is granted, including startup before the
  first frame. The owner can collect the result once or discard it.
- The default Windows build leaves recording disabled. With `windows-recording`,
  choose a screen or window in the system picker. Windows Graphics Capture,
  D3D11 and Media Foundation produce a silent H.264 MP4 under the same time,
  geometry, frame rate and byte limits. Closing or resizing the selected source
  may finish a shorter recording. A GPU or encoder error must discard it.
  See [native acceptance](../../../../../docs/runbooks/windows-capture.md).
- See [Linux dependencies](../../../../../docs/release/desktop.md#linux-x86_64-build-sign-and-bootstrap).
  Pasting and importing images remain available without a working portal or encoder.
- `capture_hotkey_status`, `capture_hotkey_register`, `capture_hotkey_unregister` —
  opt in for this Windows session to open or focus Capture with **Ctrl+Shift+4**.
  The shortcut takes no image and starts no recording. An existing window
  handles `atrium://activate-capture` through its navigation guards. Quit
  invalidates pending key presses and requests unregistration.
- `capture_draft_save`, `capture_draft_load`, `capture_draft_list`, `capture_draft_delete` —
  local draft store under `<app data dir>/capture/drafts/v2-<owner hash>/<uuid>/` with
  atomically replaced `draft.json` and immutable `media.bin`. Legacy directories
  without trustworthy ownership remain untouched. The store enforces canonical UUIDs,
  rejects symlinks and Windows reparse points, limits metadata/media sizes and
  draft count, checks PNG/WebM/MP4 signatures and redacts text and trace JSON
  before persistence. Unix permissions are `0o700` for directories and `0o600`
  for files, with descriptor-relative access on Linux. Windows requires a
  protected DACL for the current user's SID and rejects unverified permissions.
  Check real NTFS inheritance and access with the Windows runbook.
- `capture_upload` — multipart `metadata` + `media` (+ optional `trace`) upload to
  `POST /api/v1/projects/{project_id}/captures` with `Idempotency-Key`; media/trace caps,
  MIME magic checks, redaction, typed error envelope mapping (401/403/404/409/413/415/429 + 
  `Retry-After`), 401 revocation via P6-01 `handle_revocation`, and no tokens in WebView args
  or errors.
- `capture_intake_create_task`, `capture_intake_attach` — idempotent JSON intake calls to
  `POST /api/v1/captures/{capture_id}/task|attach` with keyring credentials.
- `capture_draft_study` reserves and confirms the local request ID for a saved
  upload. It checks the account, draft revision and capture ID inside the store.
  The private request ID and start time stay outside the exported evidence.

**Save draft** keeps the capture local. **Create task** uploads it and requests a
queued implementation goal. When approval is required, the task stays in Backlog.
**Create design study** starts a standalone study. Successful actions show **Open
task** or **Open design study** in the editor. Screenshot discussion is optional;
only explicitly approved text goes into the task.

## Manual screenshot import

The New capture screen can add an existing screenshot through the **Choose screenshot…** file
picker or by pasting from the clipboard with **Ctrl+V** anywhere in Capture. Import accepts
PNG, JPEG and WebP up to 25 MiB, validates magic bytes and dimensions, normalizes JPEG/WebP to
PNG, and opens the result as a normal local screenshot draft ready for annotation, offline
export and upload. Manual import works even when the native screen-capture backend is
unavailable.

## Video playback

Restore a local WebM or MP4 draft, including a draft from an offline bundle.
Playback depends on WebView codec support. Press **Play video** or seek using the
slider. Starting a drawing pauses playback and saves the media time in integer
milliseconds. Selecting a timed note jumps to the first frame of its range.
Ranges include both endpoints. Point markers are visible within 150 ms of their
timestamp. Seeking cancels an unfinished stroke. If decoding or the dimensions
or duration check fails, the original and the notes remain available locally.

The preview plays muted. Any original audio remains in the exported or uploaded
clip. Opening or playing a draft does not start a screen recording.

## Capture → Design Studio

The editor exposes **Create design study**: the shell injects `createDesignStudy` (wired
to the Studio `POST .../design/studies` auto-start generation API) and `onOpenDesignStudy`. The
study title defaults to the captured page title or the summary for native display captures.
For screenshots the brief includes the bounded summary and page title. A typed
`source_capture` holds the upload receipt's capture and visual round IDs. The server
checks access and adds the selected screenshot's notes to generation. A video
study uses a text brief with timed notes. The original media is uploaded to the
project; the generator receives no clip, image, trace or source URL from Capture.
Start directly in Studio for an independent text study.
The study has no `DesignStudy` backing task. Success shows a primary **Open design study**
deep link (`atrium://open?window=studio&project_id=...&study_id=...`) to the Studio study detail
for human variant review/approval. Failures are localized with idempotent retry keys, and the
section has EN/CS labels plus status/alert regions.

If the reply is lost, restore the same draft and choose **Create design study**
again. The desktop reuses `desktop-design_study:<request_id>` and shows the
study's current state. An untitled capture uses a stable UTC timestamp even if
the desktop language changes. The server retains keys for 24 hours. After
23 hours 55 minutes, or if the clock moves behind the saved start, check Studio
for an existing study before explicitly requesting a new one.

When Studio has returned a valid study and the local acknowledgement fails,
**Open design study** still works. **Retry storage** writes only the local
confirmation for that study. Restore the draft if another window changed it.
After confirmation, another **Create design study** starts a separate study.

## Local verification

```bash
npm test --prefix apps/desktop -- p5_05 p5_02_capture_previews capture-video linux-capture
npm run typecheck --prefix apps/desktop
npm run build --prefix apps/desktop
node packages/tokens/scripts/lint-no-raw-colors.mjs apps/desktop/src/modules/capture apps/desktop/tests/p5_05_*

cargo test --locked --manifest-path apps/desktop/src-tauri/Cargo.toml --all-targets
cargo test --locked --manifest-path apps/desktop/src-tauri/Cargo.toml -p atrium-windows-capture --all-targets
```

Clean-profile Windows capture and hotkey tests require owner consent. Synthetic
fixtures and cross-compilation cannot verify the system picker, WebView2 or a
device's encoder. Keep `windows-recording` opt-in until those checks pass.
