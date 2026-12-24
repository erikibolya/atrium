# AT-S08 — Large Brief maps and keyboard access

Local desktop verification, 2026-12-24. Base `0068930`, branch `fix/manual-brief-performance`.
Independent review follow-up completed locally. No production service or data involved.

## Reproduction

Use Node 24 (tested 24.24.0 on Windows). Run `npm ci` and `npm run build` in
`packages/tokens`, `packages/annotations`, `packages/ui`, in that order. In `apps/desktop`
run `npm ci`, `npm test -- --maxWorkers=3`, `npm run build`, `npm run lint:colors` and
`npm run test:brief-map`. The last command requires installed Chrome and a free loopback
port 15408. It runs one Playwright worker against Vite, separately from jsdom tests.
To reproduce the baseline in a clean checkout of `0068930`, apply just the desktop
package manifests, Playwright config and `tests/e2e` files from this change and run
`npm run test:brief-map -- -g "large map"`.

The fixture mounts `BriefModule` with desktop styles, shared UI and the existing synthetic
Brief API. One portfolio and one journey contain 2,998 states, 2,997 navigation edges,
12 main steps and 2,986 alternatives. Each state selects two frames from a pool of
1,200 generated 320 × 180 WebP previews. The Tauri stub records original lookups and
returns no originals. No live requests, native file dialogs or external assets are needed.

## Measured results

Chrome 159.0.8154.108, Vite development build, default 1280 × 720 viewport.
One warm-up and five fresh page loads per version. Medians in milliseconds; rows with
ten changes report the sum of ten event durations per load.

| Operation | Before | After | Five samples before → after (ms) |
|---|---:|---:|---|
| Mount to journey heading | 149.6 | 114.2 | 257.3,139.0,122.3,149.6,162.2 → 244.7,113.3,114.2,88.7,115.0 |
| 10 search updates ending at Screen 2997 | 168.0 | 137.9 | 157.0,168.0,175.3,208.1,166.8 → 133.9,146.6,137.9,129.7,138.5 |
| 10 preview state changes | 448.7 | 125.6 | 448.7,449.4,490.8,439.1,445.4 → 121.9,135.4,125.6,127.7,122.0 |
| Switch to Functional map toolbar | 44.5 | 49.1 | 48.2,43.4,38.8,44.5,46.0 → 50.2,59.4,43.8,48.3,49.1 |
| 10 approved/draft filter changes | 266.5 | 157.7 | 266.5,239.0,277.8,261.4,287.7 → 155.4,149.8,157.7,163.7,157.7 |

Measurement starts after fixture creation. A mutation observer forces layout of the
first heading. Subsequent timings run inside Chrome from DOM event dispatch through
React commit and a layout read of the target. They exclude automation round trips,
network, asynchronous paint, image decode and final React Flow fitting. The functional
map switch was 4.6 ms slower in this sample despite removing a redundant index build.
These are local observations; tests enforce work counts and rendered behavior instead
of a machine-specific latency threshold.

## Regression evidence

- On the base, the workspace was copied twice on open and both tabs built an index.
  Each now happens once during open and direct tab switching. Changed graph inputs
  invalidate the shared index. Search text is lazy and keyed by immutable node identity;
  the old search read the same summary twice for two queries. A replaced node now
  matches the new Czech text and loses the old match.
- Frame changes reuse the alternative option elements and path membership calculation.
  Filtering keeps the selected inspector mounted without rebuilding its contents.
  The result list shows 50 entries; the benchmark allows at most 11 original lookups
  for opening a state and switching frames ten times.
- Old ArrowDown left focus in search at both scales. The fixed path navigates results,
  closes with Escape, reopens with ArrowDown and moves focus to the selected detail.
  The graph previously omitted the selected alternative on return and ended at state
  63 when state 299 was selected in a 300-state path. The bounded window now follows
  selection, with original step numbering and neighbours. Enter on a journey graph
  node selects it, then Previous selection restores the prior node.
- Chrome: 3/3 tests passed. Zoom is modeled by CSS viewport and device scale factor:
  1024 × 576 at 1.25, 853 × 480 at 1.5. Tests compare scroll/client widths of the
  document, module, workspace, panel and maps. Critical controls must be enabled,
  in view after scrolling and unobstructed at their center. Internal vertical scrolling
  remains available. This covers the Brief module in Chrome; native WebView zoom,
  screen readers and the surrounding Tauri shell were not exercised.
- At each scale the test edits a review note, changes selection, returns to frame 2
  and the Review panel, saves revision 2, checks the entire stored workspace against
  the expected one-field change, returns to Project contents and reopens the note.
  Five requests for just three original keys were recorded through this sequence and
  the subsequent functional map visit. Persistence is verified at the in-memory
  desktop API boundary; server storage and restart recovery are outside this run.

## Local checks

- Desktop Vitest: 497/497 across 60 files. Shared packages: tokens 50/50,
  annotations 41/41, UI 51/51. Desktop typecheck, production build and color lint passed.
  The two zoom tests passed again after adding Tab traversal, typing the note character
  by character and checking focusability and hit testing of the results and textarea.
- Vite reported the large bundle and `use no memo` directive warnings. `npm audit`
  reported the existing Zod 4.3.6 advisory GHSA-mrhx-c7xc-m3w5. No unrelated upgrade.
  No Rust, database or native application tests were run for this frontend change.

## Review follow-up

On `4b5ebba`, two new workspace cases failed with `journey.main?.includes is not a function`.
For an object with key `0` or a number, initial selection, mode selection on return from
Functional map and breadcrumb navigation now ignore the invalid path. The selected child
remains visible and navigation issues no writes. Desktop typecheck and 47/47 Vitest cases
passed across workspace, flowmap, spec and brief-contents. Chrome tests were not rerun
for this follow-up.

## Combined Brief verification (0182c91 plus S06/S07)

Additional paired Vitest/jsdom measurement on Windows, using an isolated copy of
`0068930:apps/desktop/src` as the baseline and the same desktop dependencies for
both versions. One warm-up pair and five measured pairs, alternating which version
runs first. The fixture follows `tests/e2e/brief.tsx` (3,000 nodes, 2,997 edges,
1,200 synthetic base64 preview placeholders). Mount through first Journey heading,
then dispatch the ten search changes from the browser benchmark, click Screen 2997
and switch between both frames ten times, checking the displayed image each time.
All runs made 11 native cache lookups, returning no originals.

| Median ms | Before | Combined |
|---|---:|---:|
| Mount | 123.7 | 137.5 |
| Ten search changes | 169.7 | 171.3 |
| Ten frame changes | 872.7 | 284.7 |

These are DOM timings under concurrent local compilation. Opening and search were
slower in this sample. The run did not measure layout, image decoding or browser
zoom. The 125%/150% geometry evidence above is from the earlier Chrome run only.

Combined desktop Vitest suite: 642/642 tests in 72 files (`--maxWorkers=2`).
The final S07 selection and link checks also passed separately (21/21).
