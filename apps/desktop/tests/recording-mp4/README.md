# Optional Capture MP4 smoke

Run from `apps/desktop` on a disposable Ubuntu CI runner after the normal shared
package builds and desktop `npm ci`. Install Ubuntu `ffmpeg` with `lavfi` and
`libx264`. The default channel needs the full Playwright Chromium installation:

```sh
node node_modules/@playwright/test/cli.js install --with-deps chromium
node node_modules/@playwright/test/cli.js test -c tests/recording-mp4/playwright.config.ts
```

For a separate job with Google Chrome Stable already installed on the runner:

```sh
MP4_BROWSER=chrome node node_modules/@playwright/test/cli.js test -c tests/recording-mp4/playwright.config.ts
```

Run separately from other desktop Vite suites sharing the E2E cache. The smoke
uses loopback port 15418. Both channels must decode the same silent H.264
Baseline MP4. Some Chromium builds lack H.264; check the logged browser version,
`canPlayType` and decoded-frame assertion. Missing support fails the run.

The desktop Capture module and TypeScript Tauri adapters run in the page.
Synthetic commands simulate a pending Windows picker, an empty GDI list and
recording completion. The test process holds draft revisions across reload.
No native picker, screen capture, Windows encoder, Rust disk storage or upload
is exercised. This smoke cannot establish Windows acceptance.
