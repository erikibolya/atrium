# Atrium v2 — owner/environment-gated blockers (final overnight state)

Update 2026-12-16 after wave D/E/P8 integration. CI on `dev` (`7084a8d`) is green; these items
could not be completed autonomously because they need owner infrastructure, credentials,
approval or a manual GUI/browser/toolchain environment, and are **not fabricated**:

1. **P0-03 Docker Compose smoke** — `compose.yaml`/`.env.example` exist and `docker compose
   config` validates, but Docker Desktop daemon on the workstation was unavailable;
   `docker compose up -d --wait postgres` must be run by the owner. (WSL native Docker Postgres
   17 was used for all DB tests.)
2. **P2-05/P2-08 live real-OpenCode WSL smoke** — fake-server/fake-runtime tests and Linux
   worker containment tests pass; `deploy/wsl/SMOKE_EVIDENCE.md` remains honestly
   BLOCKED/NOT RUN until an owner-provided WSL OpenCode binary/provider auth + systemd
   environment is available (see `deploy/wsl/SMOKE_RUNBOOK.md`).
3. **P4-02 sandbox containment / P4-04/05 CI provisioning** — process-mode and real local
   Chrome/dotnet adapter renders were exercised on Windows; real bubblewrap/Docker containment
   and Linux CI Chromium/.NET toolchain provisioning are not present on the GitHub runner
   (`p4_04` skips honestly when headless browser cannot start; CI provisioning follow-up).
4. **P5-02 derived media jobs** — thumbnail/contact-sheet derivation returns typed
   `derivation.status = "unavailable"` (`derivation_not_configured`); no fake derivatives.
5. **P5-05 real Windows capture backend / clean-profile smoke** — capture module, draft store,
   redaction, offline queue and UI are tested; production screen/video/global-hotkey backends
   fail closed (`capture_backend_unavailable`/`video_capture_unavailable`/`hotkey_unavailable`)
   pending native provider integration and manual owner smoke.
6. **P5-03/P5-04 extension real-browser e2e** — 130 unit/component/build-validator tests pass;
   Playwright/Chromium is not installed in the workspace, so unpacked Chrome/Edge smoke
   (tabCapture/offscreen MediaRecorder/debugger trace) remains manual.
7. **P6-07 updater signing / clean-profile smoke** — version/build info, fail-closed manifest
   verification, channel manifests/scripts, manual release workflow and owner runbook are in
   place; real minisign key ceremony, CI secrets, HTTPS endpoints, real update
   install/relaunch and clean-profile Windows smoke are owner-gated (`docs/release/desktop.md`).
8. **P8-03 live legacy import** — sanitized export→Atrium import CLI + synthetic fixture tests
   exist; live old AgentAtrium Postgres/Redline session import and server-side legacy ID map
   are not implemented/claimed. Old repos were only read as references and remain untouched.
9. **P8-04 dogfooding / burn-in** — not run overnight (requires switching real development to
   Atrium v2 workers and owner supervision); fallback remains old AgentAtrium.
10. **P8-05 rebrand/release/archive** — docs/cutover runbook and draft release notes exist;
    final domain/trademark/app-id (`dev.erikibolya.atrium`) verification, final icons/brand
    assets, release tag/publish and archiving old AgentAtrium/Redline require explicit owner
    approval (never push `main`/tags automatically).
11. **P8-01/02 partial UI seams** — Brief links panel exposes access-checked metadata/previews
    but no inline capture thumbnail renderer; sketch shape editing is label/add/remove plus
    server/core coordinate validation/clamping; task dependencies are structured description
    references rather than a new dependency table.
12. **P7-01 observability limitations** — logs are a bounded in-process ring (single-process,
    lost on restart); alert transition state is in-memory (no persisted alert table/audit).
13. **P4-06/P4-07 render manifest seam** — real adapter `design.render` completion validates
    job request id; rebuild completion aligns to worker-generated request id (documented
    cross-task follow-up to verify with real adapters end-to-end).

Owner cutover checklist: `docs/cutover/CUTOVER.md`; backup/restore: `docs/runbooks/backup-restore.md`;
desktop release: `docs/release/desktop.md`; mobile API spike: `docs/mobile/MOBILE_SPIKE.md`.
