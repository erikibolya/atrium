# P5-05 Windows Capture smoke (owner approval required)

**Pending on Windows.** The [local checks](../TESTING.md) cover recording ownership,
queue recovery and Linux playback. They cannot establish Windows picker, encoder,
WebView2 or NTFS behaviour. Run each case separately on clean Windows 10 and 11
x64 profiles. Windows 10 1809 (build 17763) is the API floor for
`Direct3D11CaptureFramePool.CreateFreeThreaded`; use a maintained image. Actual
availability depends on the runtime probe. This exercise does not qualify a signed
package or enable video by default. Keep the [release checklist](../release/desktop.md#6-clean-profile-windows-smoke-checklist-manual-owner-gated) separate.

## Prepare the isolated test

- Obtain approval for the exact revision, disposable snapshots, sources and local
  upload. Use a standard user, local NTFS profile and temp directory, interactive
  graphics session, D3D11, Media Foundation H.264 and Evergreen WebView2. No
  installation, elevation, policy changes, signing, updates or publication.
- Before opening Capture (even thumbnails can expose pixels), clear all displays
  of real data. Use only a local moving counter over a numbered colour grid with
  distinct corners and a second dummy window marked B. No notifications, shared
  desktops, credentials on screen, camera or microphone.
- Have the owner provide an isolated loopback [Atrium server and PostgreSQL 17](../../README.md)
  with disposable artifact storage, no workers or external integrations. Verify
  the endpoint before signing in. Use a synthetic project member, a second
  account without access and a second profile. Use the OS keyring; if using a
  [scoped PAT](../../apps/desktop/src/modules/capture/connection/README.md), allow only
  this project, with `capture:write` for upload and `task:write` for task creation
  plus the required reads. A viewer can upload captures; use a read-only token
  for a denied-write check. Only the server operator inspects PostgreSQL.

## Build locally

Use an already provisioned **x64 Developer PowerShell** from the repository root
([toolchain](../TOOLCHAIN.md), stable Rust MSVC, Windows SDK, Node 24.15+ within
24.x, locked dependencies already available). Stop on any failure or unexpected
linker. Run the two builds in separate clean checkouts of the same revision with
default Cargo output paths; run only one client per fresh snapshot.

```powershell
where.exe link
rustc -vV
node -v
$target = 'x86_64-pc-windows-msvc'
$manifest = 'apps/desktop/src-tauri/Cargo.toml'
npm run build --prefix apps/desktop
cargo test --locked --manifest-path $manifest --target $target -p atrium-windows-capture
cargo test --locked --manifest-path $manifest --target $target -p atrium-desktop --test p5_05_capture
cargo test --locked --manifest-path $manifest --target $target -p atrium-desktop --features windows-recording --lib windows_video
cargo test --locked --manifest-path $manifest --target $target -p atrium-desktop --features windows-recording --test p5_05_capture
```

Verify MSVC `link.exe` first and the matching Rust host. Require
`synthetic_nv12_produces_one_avc_track_in_memory` to pass on the positive
image: it exercises the inbox encoder without opening a picker. Choose **one**
build line per checkout, then launch the local executable:

```powershell
# Control
npm run tauri:build --prefix apps/desktop -- --no-bundle --target $target
# Experimental (second checkout only)
npm run tauri:build --prefix apps/desktop -- --no-bundle --target $target --features windows-recording
```

```powershell
& ".\apps\desktop\src-tauri\target\$target\release\atrium-desktop.exe"
```

## Exercise Capture

1. **Both builds:** tray → **Open Capture** twice should focus one window.
   Close while idle, reopen and check GDI screen, window and region PNGs against
   the grid (25 MiB maximum). Check physical edges on preconfigured mixed-DPI
   displays, including a negative origin if available. The control must show
   video unavailable. The feature build probes WGC/D3D11 and the encoder once
   per process (8 s budget); on an already unsupported image expect unavailable
   video and working screenshots. A failed positive probe blocks video sign-off.
   - Leave **Start live preview** off. Use Tab to select **Left**, **Top**,
     **Width**, **Height** in physical pixels relative to the selected display.
     Capture one corner pixel and an edge strip, then check out-of-bounds inputs.
     For screen and region PNGs, the invoking window should hide for the snapshot
     and return afterwards, including on failure. Verify it is absent in the PNG.
   - Explicitly start the preview. Only the selected source should refresh every
     two seconds. A region preview exposes the whole display. Switch source or
     mode, or hide the window: require fresh opt-in. Repeat after changing window
     geometry or disconnecting a synthetic display. A stale selection must fail
     safely; never substitute a different display or window.
   - Check the global shortcut is off at launch. Enable **Open Capture with
     Ctrl+Shift+4** for this session. From the counter window, press it once,
     then hold it: expect one focused Capture window and no screenshot, preview
     or recording. Switch that window to Brief and try again. Test an unsaved
     Design study and choose **Keep editing**. An open Capture editor must retain
     its draft. Check no action during selection, recording or restart preparation.
     Disable the shortcut and check again. Test a conflict only if a disposable
     fixture already owns that shortcut. Quit after enabling, confirm release
     and relaunch with the shortcut off. Record actual `WM_HOTKEY` delivery and
     foreground focus separately from the registration status.
2. **Feature build:** select B for screenshots. Verify **Start recording** requires
   fresh consent. Cancel the Windows picker, then retry and choose the counter.
   Check the single system dialog belongs to the invoking visible Atrium HWND
   and the UI remains responsive. Only `windows:picker` starts video; no GDI
   source, HWND or title should select it silently. Repeat with a synthetic
   display. Check the indicator, countdown and that a second window cannot
   take over, stop or collect the session (owner page/window and recording ID).
3. **Stop recording** after 5–10 s. In WebView2 play, pause, seek and add a timed
   annotation. Check counter motion, orientation, colours and corners. Repeat
   on each DPI. With an already available local media inspector check the saved
   `media.bin`: one H.264 video stream in MP4, no audio stream (muting proves
   nothing). [Native limits](../../apps/desktop/src-tauri/crates/atrium-windows-capture/src/lib.rs):
   input ≤8192 per edge and ≤4096×2160 total pixels; even output ≤1920×1080,
   aspect preserved without enlargement, ≤30 fps, ≤64 MiB, ≤120 s.
4. **Separate runs:** close or resize the source, then move it between DPIs.
   A detected closure or pixel-size change ends capture; a valid prefix may
   survive, loss before usable frames must fail. Never switch to B. Leave a
   stable moving source running past 120 s without pressing Stop. Time from
   native sharing, excluding picker wait. Check capture ends independently of
   UI polling, then the editor collects once. Allow finalization latency; inspect
   the actual duration and last counter. An earlier limit/error cannot prove
   the time cutoff.
5. **Discard:** try closing the owner while active (close should be vetoed),
   then **Cancel recording**. Separately reload the owner during selection and
   while recording where WebView2 permits it. Dismiss any stale dialog. Verify
   sharing ends, no draft/upload appears, stale controls cannot collect and a
   fresh consent works. Mark inaccessible reload paths untested. If stop is
   unconfirmed, retry Stop/Cancel and verify the OS indicator; never start a
   second session to recover.

## Verify persistence and reconnect

- **Save draft** with a synthetic summary and timed note. Expect **Local draft**
  and zero uploads. Under `%APPDATA%\dev.erikibolya.atrium\capture\drafts\v2-<owner hash>\<uuid>\`
  inspect `draft.json` and `media.bin` locally. Compare `media_sha256` with
  `Get-FileHash` (SHA-256), `draft.media.size_bytes` with file length and media
  metadata with playback. Check `Get-Acl` on private directories and files:
  current user owns them, inheritance protected, one allow entry for that user.
  Use the crate tests for unsafe ACLs, aliases and reparse points; never relax
  profile ACLs. Record skipped privilege-dependent cases.
- Tray → **Quit Atrium**, relaunch, sign in as the same profile/server/account
  and **Restore**. Verify digest, project, summary, note time and overlay. Edit
  and save again: revision changes, media digest stays fixed. Switch profile or
  account; no listing, restore or replay across owners. Return to the original.
- Have the operator interrupt only the isolated test connection. Verify offline
  status and local save. Reconnect and verify the same identity. **Create task**
  on a disposable draft with a fresh summary; to test retry, have the fixture
  drop the upload response after commit. An already offline action can stop
  before enqueue. Check **Queued** or **Upload failed**, reconnect and use
  **Retry upload** if offered. Upload recovery alone need not create a task.
  Check the receipt before completing intake. After another full restart match
  **Uploaded**, receipt and task link to exactly one server capture, matching
  artifact digest and one intended task in PostgreSQL. Verify denied writes
  produce no new rows or success receipt.

**Stop immediately** on unexpected content, destination, privilege prompt,
owner leakage, unsafe storage, continued sharing or duplicate writes. End the
test process if necessary, isolate the snapshot and notify the owner. Keep
only a sanitized pass/fail/blocked table: revision, build flags, OS build,
WebView2 and GPU/driver versions, DPI, timings, stream properties, byte counts,
digest/ACL match, row counts and error codes. Exclude media, titles, paths,
identifiers, tokens, raw logs, JSON and database dumps. Have the owner retire
the fixtures and snapshots after review.
