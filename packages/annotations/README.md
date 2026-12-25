# @atrium/annotations

Framework-free TypeScript implementation of the Atrium **capture / annotation schema v1** from
`docs/CONTRACTS.md` §8, shared by the MV3 extension (`apps/extension`) and the desktop Capture
window (P5/P6). It has **zero runtime dependencies** and requires no DOM or canvas — only pure
math, validation and serialization.

## Commands

```bash
npm install --prefix packages/annotations   # dev-only: typescript + @types/node
npm run typecheck --prefix packages/annotations
npm run build --prefix packages/annotations
npm test --prefix packages/annotations      # build + node --test on dist/test/*.test.js
```

Note for the extension build: run `npm run build --prefix packages/annotations` before building
`apps/extension` (it consumes this package's `dist/`).

## Schema v1 rules

- **Coordinates** are normalized floats in `[0,1]` relative to the media's **natural** pixel
  dimensions (`media.width`/`media.height`), origin top-left, x right, y down — never CSS pixels
  or viewport-relative coordinates.
- **Shapes** (`Annotation.type`):
  | type | geometry | rules |
  | --- | --- | --- |
  | `rectangle` | `x, y, width, height` | `width > 0`, `height > 0`, `x + width <= 1`, `y + height <= 1` |
  | `ellipse` | bounding box `x, y, width, height` | same as rectangle |
  | `arrow` | `from {x,y}`, `to {x,y}` | endpoints in `[0,1]` |
  | `freehand` | `points [{x,y}...]`, `closed` | 2..4096 points |
  | `pin` | `x, y, number` | `number` integer >= 1, unique per capture |
- **Common fields**: `id` (canonical lowercase UUIDv7, client drafts may generate temporary
  UUIDv7 IDs), `style { color: "#RRGGBB", stroke_width (0 < w <= 1, fraction of
  min(width,height)), opacity 0..1 }`, optional `time`, optional plain-text `note` (max 4000,
  lives in the side panel and is never burned into the canvas), optional `author`/`created_at`
  only on server-persisted rows.
- **Video timecodes** are integer milliseconds from media start: marker `{ "at_ms": 12000 }` or
  range `{ "start_ms": 12000, "end_ms": 15500 }` with `0 <= start_ms < end_ms <= duration_ms`.
  `time` is required for video annotations and optional for other kinds. A video capture's
  `media.duration_ms` must be a positive integer.
- **Media metadata**: `artifact_id` (UUIDv7), `sha256: <64 lowercase hex>`, lowercase IANA
  `mime`, positive integer `size_bytes`/`width`/`height`, nullable `duration_ms`/`fps`/
  `frame_count` (explicit `null` when not applicable).
- **Capture** fields follow the wire example in `docs/CONTRACTS.md` §8.1, including required
  nullable `task_id`, `run_id`, `trace_artifact_id` and optional `summary` (max 4000). Strict
  validation rejects unknown fields with `unknown_field`. Issues use RFC 6901 JSON Pointer paths
  (`location: "body"`) and codes `required`, `invalid_format`, `invalid_coordinate`,
  `out_of_range`, `invalid_enum`, `too_long`, `unknown_field`, sorted by
  `(location, path, code)`.
- **Rounds** (`VisualRound`, §8.3) and client-local **offline drafts** (`CaptureDraft`: draft v1
  is screenshot-only; `image_data_url` stays client-side; `draftToCapture()` materializes the
  wire `VisualCapture` after the image is uploaded and has an `artifact_id`/`sha256`) are also
  covered. Video drafts arrive with P5-04.

`CAPTURE_SCHEMA_ID` mirrors the `$id` of `crates/atrium-contracts`' exported
`docs/api/capture.v1.schema.json`
(`https://contracts.atrium.local/schemas/v1/capture.v1.schema.json`). Keep types/fixtures in
sync with that JSON Schema; note the Rust contract currently allows omitted optional capture
fields (`url`, `page_title`, `round_id`, `trace_artifact_id`) and a default `closed: false` on
freehand, while this strict v1 validator follows the `docs/CONTRACTS.md` §8 examples (required
nullable fields, explicit `closed`). Reconcile in P5-01 when the schema becomes normative for the
server.

## Modules

```
src/
  constants.ts    schema version, enums, caps, regexes
  types.ts        snake_case wire DTO types + client CaptureDraft
  ids.ts          UUIDv7 generation (injectable randomness) / validation / timestamp decode
  validation.ts   validate*/assert*/migrateCapture, CaptureValidationError,
                  UnsupportedSchemaVersionError
  geometry.ts     clamp01, dragRect, natural <-> normalized, fit layout / viewport scaling,
                  bounds, hit tests, translate/clamp, pin numbering, polyline simplification
  timecode.ts     seconds <-> ms, format/parse timecode, marker/range builders,
                  annotationVisibleAt / annotationTimeSpan
  render-plan.ts  normalized annotations -> natural-pixel RenderOp instructions for canvas
                  compositing (pure math; renderer supplies pin label color token)
  serialize.ts    stableStringify (sorted keys), serialize*/parse*, draftToCapture
  index.ts        barrel export
```

### Quick example

```ts
import {
  newUuidV7,
  validateAnnotation,
  computeFitLayout,
  viewportToNormalized,
  buildRenderPlan,
  serializeCapture,
  makeRangeTime,
} from "@atrium/annotations";

const annotation = {
  id: newUuidV7(),
  type: "rectangle",
  x: 0.1, y: 0.2, width: 0.3, height: 0.25,
  style: { color: "#f43f5e", stroke_width: 0.003, opacity: 1 },
  note: "Button overlaps the footer",
};
const result = validateAnnotation(annotation);
if (!result.ok) throw new Error(result.issues[0]?.message);

// Overlay pointer (CSS px) -> normalized using the frozen screenshot's natural dimensions:
const layout = computeFitLayout({ width: 1440, height: 900 }, { width: 800, height: 600 });
const point = viewportToNormalized({ x: 400, y: 300 }, layout); // { x: 0.5, y: 0.5 }

// Annotated PNG / canvas renderer instructions in natural pixels:
const plan = buildRenderPlan({ width: 1440, height: 900, annotations: [annotation] });

// Deterministic JSON for offline export:
const json = serializeCapture(capture);

// Video annotation timecodes (integer ms):
const time = makeRangeTime(12_000, 15_500, 20_000);
```

## Tests

`src/test/*.test.ts` compile to `dist/test/*.test.js` and run with Node's built-in test runner
(41 tests): UUIDv7 encoding/validation, every shape rule, style/note/id/media/timecode
validation, issue sorting, rounds/drafts, coordinate conversions and viewport fit layout,
bounds/hit-testing/translation, polyline simplification, timecode format/parse/visibility,
render plan ops/bounds, deterministic serialization/parsing and `draftToCapture`.
