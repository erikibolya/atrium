# Optional WebM contact sheets (P5-02)

`crates/atrium-server/src/visual/derivation/contact.rs` provides synchronous
`decode(bytes, width, height, duration_ms)`. The caller owns the
`ATRIUM_VISUAL_WEBM_CONTACT_SHEETS=1` opt-in, PNG encoding, publication and
access control. Keep the flag off by default. Call on the blocking upload
preparation path before acquiring database locks. Treat `None` as unavailable:
retain the original capture, publish no sheet and never retry outside isolation.
No backfill or persistent work queue is included.

## Host requirements

Use an unprivileged Linux service account with working user, PID and network
namespaces, `/proc/self/fd` in the launcher environment and trusted, patched
system tools at these exact paths:

- `/usr/bin/python3` runs a fixed isolated `-ISB` launcher. It closes inherited
  descriptors above stderr, checks the resulting descriptor set and replaces
  itself with bubblewrap. It never parses media. Bubblewrap alone can forward
  non-CLOEXEC descriptors.
- `/usr/bin/bwrap` must support `--disable-userns`, `--unshare-all`,
  `--unshare-user`, `--die-with-parent` and read-only mounts.
- `/usr/bin/prlimit` and `/usr/bin/ffmpeg` must run with just the read-only
  system library trees `/usr/lib` and, where present, `/usr/lib64`. Keep secrets,
  application data and project mounts out of those trees. FFmpeg needs the
  Matroska/WebM demuxer, VP8 decoder, pipe protocol, settb, metadata, scale
  and format filters, passthrough timestamps and RGB24 rawvideo output.

These are optional host tools. No binaries are bundled. Do not grant the service
privileged container access, mount a Docker socket or loosen host security
policies to make the probe pass. If namespaces, the loader layout or required
features are unavailable, leave the feature off. Set service-level memory,
CPU and process-count limits as well; `prlimit` applies per process.

## Accepted input and output

- At most 8 MiB, 1920×1080, 10 seconds, one VP8 video track numbered 1,
  millisecond ticks, 4–300 visible, unlaced SimpleBlocks with strictly
  increasing PTS. Audio, VP9, BlockGroups, content encodings and unsupported
  EBML layouts are unavailable. Unknown-size Segment and final Cluster are
  allowed. Each parsed container has a 512-element limit.
- Declared WebM duration, when present, must match within 1 ms. Streaming
  recordings can omit it. The first and last frame must be within one second
  of the respective ends; each timestamp must be inside `[0, duration_ms]`.
  Capture uses the start of the final video frame for a streaming WebM with
  no reported duration. Its fourth tile can therefore be exactly at the end,
  including 10,000 ms. The length of that final frame may be unknown.
  Decoded dimensions must match, and each decoded PTS
  must agree with the corresponding packet. Any discrepancy discards the sheet.
- One active decode per server process, no waiting. The subprocess has a
  five-second wall deadline, three CPU seconds, 512 MiB address space, 32 file
  descriptors, zero core/file size, no host network, no project, home or
  artifact mounts and no inherited environment. The launcher caps the stack at
  8 MiB and sets `MALLOC_ARENA_MAX=1` inside the sandbox to bound virtual memory
  reserved by FFmpeg pipeline threads. The parent caps RGB at
  12,960,000 bytes and timestamp output at 32 KiB. Neither stream is logged.
- The result contains four actual frames in row-major order, selected at
  indices `0`, `floor(last/3)`, `floor(2*last/3)`, `last`. Each fits 160×90
  without upscaling. The sheet is packed RGB24, at most 320×180, with four
  corresponding millisecond timestamps. Preserve these in artifact metadata.

## Verification before enabling

On the intended Linux build, use a disposable PostgreSQL 17 `TEST_DATABASE_URL`:

```sh
cargo test --locked -p atrium-server --lib visual::derivation::contact:: -- --include-ignored --test-threads=1
cargo test --locked -p atrium-server --test p5_02_contact -- --include-ignored --test-threads=1
cargo test --locked -p atrium-server --test p5_02_video_headers -- --include-ignored --test-threads=1
```

Require five passing decoder tests, including `real_webm_contact_sheet` and
`real_webm_contact_sandbox`. A zero-test result is a configuration failure.
The two explicit integration probes additionally require the FFmpeg lavfi
source and libvpx encoder, `/usr/bin/sleep` and Python's standard library.
They check synthetic four-colour pixels and PTS, forged dimensions, overflow,
inherited FD 77, namespace visibility, timeout and descendant teardown.
Require seven passing contact sheet tests and four passing video header tests.
Check the saved PNG, ordered timestamps ending at 750 and 10,000 ms, upload,
replay, access, retention and preservation of the original on derivation failure.
The [CI script](../../scripts/ci/decoder.sh) also checks the proof fixture. Recheck
after changes to the base image or sandbox policy.
