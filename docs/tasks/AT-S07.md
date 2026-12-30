# AT-S07 — Return from a Design study to the exact Brief state

## Scope

Atrium repository only. No deployment, live data or configuration changes. Tests use synthetic
Briefs, projects, variants and PostgreSQL fixture databases; no secrets or private data are
committed.

## Behavior

- A Design Studio study created from Brief persists a link in `design_study_brief_links` storing
  the owning `project_id`, Brief document `brief_id`, immutable `brief_revision`, screen-specific
  `node_id`/step, origin `screen` and original selection `state` (`selected_node_ids` /
  `selected_sketch_id`), plus the human-approved/selected `variant_id` once a design decision
  selects a variant.
- `POST /api/v1/projects/{project_id}/briefs/{brief_id}/design-studies` creates the same
  independent, auto-approved-brief, auto-generation study (no board task) while persisting the
  origin link in the same transaction. The request is strict and validated; unknown fields,
  empty/unsafe node ids/screens, revision 0, oversized state, malformed persisted selection state
  (`selected_node_ids`/`selected_sketch_id` wrong type/unsafe/oversized or referencing missing
  revision nodes/sketches) and non-existent revision/node are rejected. Archived Briefs, foreign
  projects and callers without both Design write and Brief read access are denied.
- `GET /api/v1/projects/{project_id}/design/studies/{study_id}/brief-link` resolves the persisted
  link against the pinned revision snapshot and the current Brief head:
  - `available` — pinned revision is current and node exists;
  - `revision_changed` — Brief advanced; link still opens the latest revision at the same step;
  - `node_removed` — the linked step disappeared from the current Brief head (safe fallback);
  - `target_missing` — Brief archived/deleted or not visible in the study project (safe fallback).
  Resolution exposes `node_title`, `brief_title`, `current_brief_revision`,
  `revision_changed`, `node_present_at_revision`, `node_present_current`, `broken`,
  `target_available`, `variant_id` and the selected variant's `round_id`. Cross-project reads
  return `404 not_found`.
- Migration `0078_design_study_brief_links.sql` enforces same-project integrity with a trigger:
  the study, Brief and variant must belong to the link project/study. PostgreSQL rejects
  forged cross-project links. The migration is additive and replay-safe (`IF NOT EXISTS` / `OR REPLACE`).
- Desktop navigation round-trips the link through `atrium://open?window=brief...` deep links,
  Brief routes and validation normalization: reopening the study selects the linked variant and
  offers a return link carrying the exact Brief id, pinned revision, node/step, screen, study id,
  variant id and original selection. The Brief restores the persisted multi-node/sketch selection
  and highlights the linked step; a changed revision shows a banner to the latest revision, and a
  removed Brief/step offers a safe return to project content.
- Design approval only records the selected variant on the link; it never mutates Brief
  approval/status/revision/`approved_revision`/`approved_at`, never approves a Brief and never
  enqueues a `merge_run` worker command. Design Studio remains human-only and never automerges.

## Origin resolution

- Both routes apply the Brief read policy (`TaskRead`, PAT `task:read` or `project:read`)
  in addition to the corresponding Design permission (`design:write` for creation,
  `design:read` for resolution).
- `brief_editor` uses `graph.nodes`, `steps` uses `workspace.steps`, and `catalog` and
  `journeys` use `workspace.spec_nodes`. An empty classic graph is valid. `journeys:N`
  selects frame N (zero-based) on the referenced spec node, the parent screen of an action,
  or the selected node. The same lookup runs on the pinned snapshot and the current head.
  A missing frame is a removed target even if the node remains. Never fall through to a
  different collection or substitute a different frame.
- The Brief archive endpoint is the document removal path. Immutable revision foreign keys
  prevent physical deletion. Missing/archived targets return no document or node title.

### Combined S06/S07 review follow-up

The database retains the pinned `journeys:N`. A successful lookup returns the
current index for navigation. Across revisions the source node must still match.
For shared originals the server follows the source binding UUID, keeping separate
names for identical bytes distinct. For legacy frames it checks the preview digest
and source name plus label (or the unchanged frame when unnamed). Missing or
ambiguous matches fall back to project contents. Only reference metadata is read.

Desktop rechecks a stale journey URL through the study link before rendering a
frame. If the resolved head has changed again or the lookup is unavailable, the
viewer stays closed. Mixed workspaces expose Steps alongside Journeys. Explicit
graph selection takes precedence over sketch lookup, including shared sketches.

On the combined snapshot before the fixes, both PostgreSQL reorder cases returned
`journeys:1` instead of `journeys:0` (including a human-approved Design variant).
Five added UI cases failed: mixed navigation, shared sketch selection, and stale
URLs with moved, missing or concurrently changed targets.

The five PostgreSQL link tests passed after integration, including shared sketch
selection and approval of a variant before the frame was moved. Further review
reproduced a stale position after restoring revision 1 from revision 2 in the
classic editor, and a missing recheck after Save. Both actions now resolve from
the editor's committed revision. Two rendered tests verify revision 3, its stored
frame order, the selected image, and zero reads of the other original.

## Routes

- `POST /api/v1/projects/{project_id}/briefs/{brief_id}/design-studies`
- `GET /api/v1/projects/{project_id}/design/studies/{study_id}/brief-link`

## Tests

- `crates/atrium-core/src/design.rs` — pure resolution rules for available, revision-changed,
  removed-node, archived/missing and screen-id validation cases.
- `crates/atrium-contracts/src/design_brief_link.rs` — strict request defaults/validation and
  rejection of unknown fields.
- `crates/atrium-server/tests/at_s07_design_brief_link.rs` — real-PostgreSQL integration tests:
  - persisted project/Brief/revision/node/screen/state link and study creation from a Brief step;
  - reopening resolves the exact step, migration replay preserves the link;
  - revision change (`revision_changed` with head revision), removed node (`node_removed`,
    broken), archived Brief (`target_missing`, broken, no title leak);
  - cross-project Brief path/read/caller isolation (`404`), role/scope enforcement, forged
    cross-project link rejected by trigger;
  - Design approval links the selected variant without changing Brief approval/status/revision
    and with zero `merge_run` commands;
  - workspace-only Journey frames (direct, referenced and parent screen), catalog items and
    steps, including colliding IDs, missing frames, and revision changes.

## Local backend verification (base `10494eb`)

- Before fixes all four expanded HTTP tests failed: Design-only PAT read succeeded, archive
  exposed the title, variant round was missing and a workspace Journey returned 422.
  The contract test also rejected the old handling of a revision above PostgreSQL bigint range.
- `cargo test -p atrium-core -p atrium-contracts --lib brief_link`: 3 passed.
- PostgreSQL 17.12, `cargo test -p atrium-server --test at_s07_design_brief_link
  --test p8_01_http --test p9_08_design_study_lifecycle --test p9_09_design_generation
  -- --test-threads=2 --nocapture`: 4 + 6 + 4 + 11 passed, no skips. This includes approval of
  a study from `journeys:1`, persisted variant and round lookup, unchanged workspace and Brief
  approval, plus existing generation/retry behavior. Desktop verification is separate.

## Desktop and native return links

Studio uses the displayed variant when returning from another round. Brief
restores explicit node IDs first, including when two nodes share one sketch.
For a sketch-only link, it selects the sketch node and clears the old selection.
Run `at_s07_design_brief_link.test.tsx` and `runtime-shell.test.tsx` for both
return paths. Native `deeplink` tests cover 32 maximal node IDs, a maximal
sketch ID, duplicate IDs, the largest signed 64-bit revision and a fully
percent-encoded 64-character screen within the 4 KiB URL bound.
