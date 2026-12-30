# P5-04 — sustained motion at the recording limit

Manual Linux integration test, outside CI. Use an isolated test environment
with Node 24, the extension dependencies, built tokens and annotations,
Playwright Chromium, Xvfb, xdotool and FFmpeg. From the repository root:

```sh
node apps/extension/tests/limits/motion/recording.mjs
```

Allow several minutes and provision `ffprobe` and `ffmpeg` in the runner.
The test builds the extension inside the runner, uses
the browser harness's private Xvfb, temporary Chromium profile and loopback
page, and replaces the page body with a canvas. No user browser, audio, trace,
upload or external service is needed. The harness removes its temporary home
and closes Chromium and Xvfb on exit. Only console measurements are retained.

The source redraws seeded 320×180 noise scaled to the viewport every 50 ms.
The centre switches from dark to bright at 60 s. The test confirms recording
in the real side panel and leaves Stop untouched. At seven checkpoints it checks
the active tab capture, offscreen document, permission, recording identity,
source activity and increasing persisted byte counts. It requires the default
120 s duration cap (including the recorder's 100 ms early stop allowance),
automatic release of session and offscreen resources, terminal `stopped` tab
status and a local WebM averaging at least 1 Mbit/s. This threshold exceeds
the low-motion duration test's 8 MiB ceiling at 120 s. Encoder settings stay
at production defaults.

The test hashes the IndexedDB media, takes the context and panel offline,
reloads the panel and verifies offline status, unchanged draft and SHA-256.
It plays the beginning, checks the dark marker, seeks via the timeline to
117 s, checks the bright decoded pixel and resumes to `ended` within one
second of the recorded duration. This checks local recovery across a panel
reload, not a browser restart, export/import or playback of every frame.

## Reading the log

- `Live`: wall time since confirmation began, session bytes, source redraws
  and sampled process tree. Redraws include startup; they are neither captured
  nor decoded frame counts. `WebM` reports final bytes, dimensions, duration
  and average container kbit/s (`8 × bytes / duration_ms`, rounded).
- `Automatic stop` includes confirmation, stream startup, recording and
  finalization. `Seek ms` includes CDP, timeline input, readiness polling
  and canvas pixel readback. Timings depend on CPU contention and Chromium.
- `Tree peak KiB by phase`: maximum sampled sum of Linux `VmRSS` for Node
  and descendants (including Xvfb and Chromium), starting after browser
  setup. The sampler follows `/proc/<pid>/task/<tid>/children` recursively,
  emits aggregate numbers only and reads no command lines or environment.
  Baseline is a single sample. Subsequent samples run every 500 ms and at
  phase transitions. `finish` starts at the last live checkpoint; `digest`
  and `offline` include whole-blob reads for the test's SHA-256 checks.
  Shared pages can be counted multiple times. Enumeration is non-atomic;
  short peaks, exiting or reparented processes may be missed. These values
  do not measure unique physical memory, extension-only usage or leaks.
  Resource release is asserted via Chromium APIs, independently of RSS.

## Timing diagnostics

The instrumented version adds 12 black/white bits around the centre marker
encoding the draw index (1-based), and records each draw's wall time. A draw
is a canvas update. The compositor, tab capture and encoder can each skip
updates. The draw log continues until the panel reports the draft ready.

After startup the test attempts to attach CDP to the isolated offscreen
document and observe the native MediaRecorder's subsequent `dataavailable`
and `stop` events. This can miss early chunks; it does not intercept `start()`.
Time zero is estimated as the stop event arrival minus the recorder's saved
elapsed time. Delayed stop dispatch therefore biases relative draw times
earlier. Without a stop event the reference falls back to the worker session
timestamp, which precedes stream startup. Event timecodes, chunk arrival
intervals and optional track counters do not establish frame presentation
times. Attaching the observer and enumerating objects may affect timing.

After the playback checks (also on seek failure), the test copies the saved
IndexedDB WebM in 1 MiB slices into the harness's private temporary home,
checks SHA-256 and runs ffprobe for packet timestamps. FFmpeg then decodes
the whole file with `-xerror`, preserving timestamps and frame cadence.
`showinfo` supplies decoded PTS in the 1/1000 time base; one greyscale row
per frame supplies the draw index. This assumes centred aspect-preserving
capture; check invalid or backwards indices before interpreting the mapping.
Last PTS is the start of the final frame, not necessarily its end.
Interval summaries report milliseconds, including the four longest gaps.
The diagnostic pass is outside recording and playback. Synchronous subprocess
execution blocks the RSS sampler; the diagnostics phase does not measure
FFmpeg peak memory. The temporary file is removed by the harness.

## Observations — Chromium 160.0.8195.19, Node 24.24.0

First run (`e2e-1798646987853580997.log`): **failed at 117 s seek**.
The WebM was 1920×1080, 26,361,443 bytes in 119,901 ms (1,759 kbit/s);
2,168 source redraws, automatic stop observed at 123,761 ms. Release, offline
reload, matching SHA-256 and dark start marker passed. The seek predicate
did not pass in 10 s; no end marker or playback to EOF was verified.
Sampled RSS in KiB: baseline 1,687,824; recording 1,862,880; finish 1,860,756;
digest 1,887,292; offline 1,927,304; playback 1,925,648.
SHA-256: `f07975877fbbffcbde6d5ef99f5667ef1e19541d2d63d96bb290f9128af11fb8`.

Diagnostic rerun (`e2e-1798647161046678554.log`): **failed duration agreement**.
1920×1080, 87,693,926 bytes in 119,900 ms (5,851 kbit/s), 2,328 source
redraws, automatic stop observed at 121,604 ms. Resource release, offline
reload, hash, both decoded markers and playback to EOF passed. Chromium
reported `Infinity` before seeking and 118.355 s after the 1,200 ms seek
to 117 s. Playback ended at 118.355 s (timeline `01:58.355`), 1,545 ms
short of the saved duration. This exceeds the existing duration test's
1 s tolerance. A shorter playable range could also explain an unreachable
117 s target, but the first run lacked range diagnostics. Neither run
isolates the cause to capture, encoding, timestamps or the player.
Sampled RSS in KiB: baseline 1,668,108; recording 1,965,848; finish 1,864,064;
digest 1,800,352; offline 1,900,864; playback 1,988,384.
SHA-256: `b04163d4c83a2f3d2a919f6ca17780b9519af6b8c57e0dfe1b046c99e7454805`.

Single instrumented follow-up (`e2e-1798647424333615934.log`): **passed**.
VP8 1920×1080, 184,345,200 bytes in 119,899 ms (12,300 kbit/s); ready
at 121,188 ms. SHA-256 of the draft, offline copy and FFmpeg input:
`0d2187fe824527a4163afd1fe4caa4d7f33212e30aa0239e07fa9ebe90931604`.
Tree RSS peak 1,924,744 KiB during capture, 2,377,536 KiB during offline
verification. Seek to 117 s completed in 1,110 ms while duration was still
`Infinity`. Chromium ended at 119.809 s, matching the last decoded PTS.

- Estimated recorder start 42 ms after session creation. Observer attached
  at 1,465 ms, missing the first chunk. Last chunk 508,712 bytes at 119,898 ms,
  `timecode` 118,851.6 ms, stop event 1 ms later. Chunk timecode would
  underestimate the playable range here.
- 2,399 canvas draws including startup and finalization; median interval
  50 ms, maximum 222 ms. The track reported 2,167 delivered, zero discarded.
  ffprobe counted 2,167 packets and FFmpeg decoded 2,167 frames. Both had
  PTS 0–119,809 ms, median gap 50 ms, 13 gaps over 250 ms, largest
  1,510 ms at 111,738 ms. Last packet reported 50 ms duration. Final
  decoded marker 2,373 maps to estimated 119,817 ms. First two markers
  read zero, so first draw identity and full drift range are unavailable.
  Later runs exclude unmapped draws from the drift summary.
- The long gaps are in the file. Canvas timing alone cannot explain them;
  the counts are consistent with gaps already at track delivery. No direct
  CPU pressure measurement or per-frame track timestamps pinpoint a stage.
  This run did not reproduce either preceding failure. Earlier temporary
  files were removed, so their last decoded PTS cannot be reconstructed.

After separating elapsed time from the playable timeline, the moving canvas
test passed with 119,899 ms elapsed and a last decoded PTS of 119,457 ms.
Chromium reached 117 s in 1,067 ms and ended at 119.457 s. FFmpeg decoded
1,120 frames. The offline panel identified the longest gap, 62,073–69,580 ms,
and navigated to it. This verifies the reported timing for that recording.
