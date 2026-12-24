# Settings → Theme: verification record

Settings regression, 2026-12-24. The previous review
requested the actual frontend results. The project's Rust check does not exercise Settings.

The worker's `dev` was `abfbbe619ef571e3c1a40a4cd7529f4872c5078a`. The task
implementation was `1ca68f914b4895d8bd0f834e458b712cf3ebcab6`. After merging
the current base into a separate task checkout, I kept the regression tests in place and
changed only `packages/ui/src/components/{dialog,dropdown-menu}.tsx` between the
two runs. I rebuilt `@atrium/ui` each time because the desktop imports its `dist/` output.

## Reproduce in a disposable checkout

Use Node 24 (tested on Windows with 24.24.0, Vitest 5.1.2). Run `npm ci --prefix`
for `packages/tokens`, `packages/annotations`, `packages/ui` and `apps/desktop`.
Build tokens and annotations with `npm run build --prefix <package>`.
For the failing run use the two components from the base above. For the passing run
use the task copies. In each checkout run:

```sh
npm run build --prefix packages/ui
npm test --prefix packages/ui -- tests/overlays.test.tsx
npm test --prefix apps/desktop -- tests/settings-theme.test.tsx
```

| Command | Base components | Fixed components |
|---|---|---|
| UI build | exit 0 | exit 0 |
| Overlays | exit 1, `1 failed \| 9 passed (10)` | exit 0, `10 passed (10)` |
| Settings | exit 1, `1 failed (1)` | exit 0, `1 passed (1)` |

Both failures were at the layer assertion (`overlays.test.tsx:227`,
`settings-theme.test.tsx:94`). Relevant output:

```text
Error: expect(element).toHaveClass("z-[var(--atrium-z-modal)] pointer-events-auto")
Expected the element to have class:
  z-[var(--atrium-z-modal)] pointer-events-auto
Received:
  z-[var(--atrium-z-dropdown)] min-w-44 overflow-hidden rounded-md ...
```

The corrected dialog supplies its layer through React context. The portal appears after
the backdrop and dialog at the same layer. The Settings test clicks every built-in choice
and System, checks the applied theme and saved preference in the test settings store,
reopens Settings, selects by keyboard and dismisses the menu with Escape.

## Additional checks on the task checkout

| Command | Result |
|---|---|
| `npm test --prefix packages/ui -- --maxWorkers=2` | exit 0, `54 passed (54)`, 7 files |
| `npm test --prefix apps/desktop -- --maxWorkers=2` | exit 0, `435 passed (435)`, 51 files |
| `npm run typecheck --prefix <package>` for tokens, UI and desktop | exit 0 for each |
| `npm run lint:colors --prefix <package>` for UI and desktop | exit 0, 32 and 191 files |
| `npm run build --prefix apps/desktop` | exit 0, Vite warned about a chunk over 500 kB |

The first desktop color scan found 17 literals in the existing Hub theme test.
The same values now live in `apps/desktop/tests/fixtures/hub.theme.json`. All
contrast, import, persistence and token assertions still run.
