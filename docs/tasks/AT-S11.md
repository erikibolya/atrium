# AT-S11 — Settings → AI Models: global default role models

Status: implemented and verified in the desktop UI test suite; awaiting independent review.

## Scope

Add a desktop **Settings → AI Models** surface for the existing AT-S09 instance-wide role model
defaults (`GET|PUT /api/v1/settings/model-defaults`). Authorized managers can choose a provider,
model and optional variant for each canonical role (`orchestrator`, `reviewer`, `programmer`,
`qa`). Before saving, the UI explains that inheriting projects switch to the new defaults while
explicit project role/agent model exceptions stay unchanged.

No credentials, project data, production resources or paid calls are part of this task. All UI
uses shared `@atrium/ui` primitives (`Tabs`, `Select`, `Input`, `Button`, `ConfirmDialog`) and
semantic `@atrium/tokens` classes; every string exists in both English and Czech catalogs.

## Implementation

- `apps/desktop/src/lib/models/model-defaults.ts`
  - Typed wire models mirroring `atrium-contracts` (`InstanceModelDefaultsView`,
    `UpdateInstanceModelDefaultsRequest`, `RoleModelDefaults`, role keys).
  - `createModelDefaultsApi` over the shared authenticated proxy client (`GET`/`PUT
    /api/v1/settings/model-defaults`, full replacement with `expected_revision`, strict response
    validation with `invalid_server_response` on malformed payloads).
  - Curated provider/model/variant suggestions plus custom provider/model/variant inputs that
    preserve arbitrary stored identifiers; client-side syntax validation mirrors the contract
    (provider/model format, no `#variant`/spaces/credential-bearing syntax, variant `[A-Za-z0-9._-]`).
  - Permission helper mirroring server rules: global `owner`/`admin` with a password session or a
    non-read-only PAT carrying `ops:admin`; members, unscoped PATs, read-only PATs and agent tokens
    remain read-only or denied.
- `apps/desktop/src/app/runtime/ai-models-settings.tsx`
  - Loads authoritative defaults from the API whenever the tab/dialog opens.
  - Per-role provider, model and variant controls with unique accessible names, disabled state for
    unauthorized principals and inline validation.
  - Save opens the shared `ConfirmDialog` with explicit consequences: inheriting projects adopt the
    new defaults, explicit role/agent exceptions are preserved, only the four instance defaults are
    updated and project data is not rewritten. Only confirming sends the `PUT` with
    `expected_revision`.
  - Save failures keep the draft and show a localized `role="alert"` (`data-error-code`) for
    validation/network/server/permission errors. `revision_conflict` (`409`) additionally offers
    **Load latest**, refetches the authoritative revision and replaces the draft with the latest
    values. Successful saves update the revision, controls and toast/notice.
- `apps/desktop/src/app/runtime/settings-dialog.tsx` / `runtime-shell.tsx`
  - Add the **AI Models / AI modely** tab wired to a memoized `createModelDefaultsApi(apiClient)`
    and the authenticated session.
- `apps/desktop/src/lib/i18n/catalogs.ts`
  - Full EN/CS strings for the tab, role labels/hints, controls, confirmation consequences,
    permission notices and every error path; placeholder parity is covered by `i18n.test.ts`.
- `apps/desktop/README.md` / `docs/TESTING.md` updated with the new surface and test inventory.
- Review follow-up: `SettingsDialog` content is bounded to the viewport and scrolls
  (`max-h-[85vh] overflow-y-auto`), and the test fake resolves project role/agent projections from
  separate persisted exception state so the UI test verifies inheritance and preserved exceptions
  through actual project API reads after saving. Selecting a custom provider without entering a
  provider id now yields an invalid reference/validation error instead of silently re-parsing a
  nested model id (for example `openrouter/anthropic/claude-sonnet-4-5`) as a different provider.
  Custom provider ids are validated as a single provider segment (`[A-Za-z0-9._-]+`, no `/`), so a
  slash-containing custom provider shows a localized validation error before any `PUT`, while
  nested model ids under valid providers continue to compose and save unchanged.

## Acceptance mapping

- `apps/desktop/tests/settings-ai-models.test.tsx` (12 tests, EN + CS; fake authenticated runtime
  with stateful `/api/v1/settings/model-defaults`, project roles and project agents handlers):
  1. Reads baseline project role/agent projections (inherited orchestrator/Aria resolve the
     current instance default; explicit programmer role and Vera agent exceptions already win),
     selects provider, model and variant, asserts the confirmation explains inheritance and
     preserved exceptions before any `PUT`, confirms, verifies the exact `expected_revision` body,
     then reads the persisted project role/agent projections and verifies inherited
     orchestrator/Aria changed to the new default while explicit programmer/Vera exceptions stay
     verbatim (and the non-overridden Milo agent still resolves the explicit project programmer
     role exception); closes/reopens Settings and verifies the saved values are read back from a
     fresh API `GET`.
  2. Verifies read-only permission states for a global member, a PAT missing `ops:admin` and a
     read-only PAT with `ops:admin` (localized notice, disabled controls, no save action/no `PUT`).
  3. Covers save failure (`500 internal_error`) retaining the draft and state plus a server-side
     permission denial (`403 forbidden`).
  4. Covers `409 revision_conflict`: alert, retained draft, untouched server revision and explicit
     **Load latest** refetch that replaces the draft with revision 2 values without a second write.
  5. Covers keyboard accessibility: focusable AI Models tab activated with Enter, focus-visible
     rings on selects, Tab order between controls, Enter on Save opens the confirm dialog, Esc
     cancels without a write, Tab moves cancel → save and Enter submits using the shared dialog.
  6. Verifies the Settings dialog viewport scroll container (`max-h-[85vh] overflow-y-auto`) and
     that keyboard Tab traversal from the first role control reaches the lower Programmer/QA
     controls and the Save action without focus escaping the dialog.
  7. Verifies Czech labels and impact text; also verifies custom-variant client validation blocks
     the confirmation/`PUT`.
  8. Regression: starts from a nested OpenRouter model (`openrouter/anthropic/claude-sonnet-4-5`),
     switches to an empty custom provider and asserts the localized validation error and no `PUT`;
     entering a valid custom provider then saves the exact nested reference and verifies the
     reopened values are loaded from a fresh API `GET`.
  9. Regression: enters a slash-containing custom provider (`custom/gateway`) with a nested model
     id, asserts the localized provider-id validation error, the confirmation does not open and no
     `PUT` is sent; correcting the provider id to `custom-gateway` saves the nested model reference
     under the valid provider unchanged.
- `apps/desktop/tests/model-defaults.test.ts` (5 tests): reference parse/compose, strict
  model/variant validation, custom provider-id validation with nested model ids, permission matrix
  and API path/response validation.

## Verification evidence

Targeted checks run in this worktree with the project-local Node 24.24.0 toolchain (dependencies
installed from the local npm cache; no network/paid calls), including the review follow-up:

```bash
npm run typecheck --prefix apps/desktop
# passed

npm test --prefix apps/desktop -- --run tests/model-defaults.test.ts tests/settings-ai-models.test.tsx tests/i18n.test.ts
# Test Files  3 passed (3)
#      Tests  23 passed (23)

npm run build --prefix apps/desktop
# tsc --noEmit + vite build passed

node packages/tokens/scripts/lint-no-raw-colors.mjs \
  apps/desktop/src/lib/models/model-defaults.ts \
  apps/desktop/src/app/runtime/ai-models-settings.tsx \
  apps/desktop/src/app/runtime/settings-dialog.tsx \
  apps/desktop/src/app/runtime/runtime-shell.tsx \
  apps/desktop/src/lib/i18n/catalogs.ts \
  apps/desktop/tests/settings-ai-models.test.tsx \
  apps/desktop/tests/model-defaults.test.ts
# clean (0 findings)
```

Earlier full desktop run on the same task branch reported 45 passing test files / 371 tests plus
4 pre-existing unrelated failures (`board-attention.test.tsx` (2), `notifications-ui.test.tsx` (1)
and `runtime-shell.test.tsx` "opens the project settings dialog from the shell project menu") that
exist on the task base and are untouched by this change.

The supervisor's `cargo test --workspace --all-targets` is authoritative for the Rust workspace
and is intentionally not run manually by the task worker. No Rust/contract/API changes were made.
