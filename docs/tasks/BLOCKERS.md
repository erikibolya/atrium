# Atrium v2 — owner/environment-gated blockers

Update 2026-12-19 after P9 completion (dev `03c1676`) and production verification. These items
could not be completed autonomously because they need owner infrastructure, credentials,
approval or a manual GUI/browser/toolchain environment, and are **not fabricated**. Each entry
separates what is shipped/tested from what remains open.

1. **P0-03 Docker Compose smoke** — `compose.yaml`/`.env.example` exist and
   `docker compose config -q` validates (re-checked 2026-12-19). The workstation Docker Desktop
   daemon is not running (and WSL Docker here has no Compose plugin), so
   `docker compose up -d --wait postgres` has still not been run locally; Postgres 17 in WSL
   and production is used for all DB tests. Owner action: run the compose smoke when Docker
   Desktop is available.
2. **P2-05/P2-08 live real-OpenCode WSL smoke** — runtime is active in production: the local WSL
   worker `local-pc-worker` (image commit `64ac753`, `ATRIUM_WORKER_RUNTIME=opencode`) has
   executed real OpenCode runs since 2026-12-16 (26 succeeded runs on the Atrium project; loop
   active rev 50). The evidence document `deploy/wsl/SMOKE_EVIDENCE.md` was never updated from
   its 2026-12-16 template/blocked state, so the systemd smoke checklist and recorded evidence
   remain a documentation gap rather than a runtime blocker.
3. **P4-02 sandbox containment / P4-04/05 CI provisioning** — process-mode and real local
   Chrome/dotnet adapter renders were exercised on Windows; real bubblewrap/Docker containment
   and Linux CI Chromium/.NET toolchain provisioning are not present in
   `.github/workflows/ci.yml` (`p4_04` skips honestly when headless browser cannot start; CI
   provisioning follow-up).
4. **P5-02 derived media jobs** — thumbnail/contact-sheet derivation returns typed
   `derivation.status = "unavailable"` (`derivation_not_configured`); no fake derivatives.
5. **P5-05 real Windows capture backend / clean-profile smoke** — native Windows screen/region/
   window capture (GDI `BitBlt`/`PrintWindow`) and global hotkeys (`RegisterHotKey`) are now
   implemented in `apps/desktop/src-tauri/src/capture/windows.rs` and wired to the Tauri
   capture commands (used by `SystemCaptureBackend` on Windows). Production video capture
   remains fail-closed (`video_capture_unavailable`), and a manual clean-profile live-capture
   smoke record is still missing.
6. **P5-03/P5-04 extension real-browser e2e** — 130 unit/component/build-validator tests pass;
   Playwright/Chromium automation is not installed in the workspace or CI, so unpacked
   Chrome/Edge smoke (tabCapture/offscreen MediaRecorder/debugger trace) remains manual.
7. **P6-07 updater signing / clean-profile smoke** — version/build info, fail-closed manifest
   verification, channel manifests/scripts, manual release workflow and owner runbook are in
   place; `scripts/desktop-release/build.mjs` requires an owner-provisioned
   `ATRIUM_UPDATER_PUBKEY` for release builds. Real minisign key ceremony, CI secrets, HTTPS
   endpoints, real update install/relaunch and clean-profile Windows smoke are still
   owner-gated (`docs/release/desktop.md`).
8. **P8-03 live legacy import** — sanitized export→Atrium import CLI + synthetic fixture tests
   exist; live old AgentAtrium Postgres/Redline session import and server-side legacy ID map
   are not implemented/claimed. Old repos were only read as references and remain untouched.
9. **P8-04 dogfooding / burn-in** — production dogfooding is active: the Atrium project loop
   (rev 50) and local WSL worker have completed 25 tasks / 26 succeeded runs since 2026-12-16
   (8 succeeded runs since 2026-12-17). Formal burn-in criteria/evidence
   (`docs/runbooks/dogfooding.md` is not present) and retirement of the old fallback still
   need owner decision.
10. **P8-05 rebrand/release/archive** — production `https://atrium.ibolya.cz` is live and the
    desktop app is installed/running from `64ac753`; docs/cutover runbook and draft release
    notes exist. Final domain/trademark/app-id (`dev.erikibolya.atrium`) verification, final
    icons/brand assets, release tag/publish and archiving old AgentAtrium/Redline still require
    explicit owner approval (never push `main`/tags automatically).
11. **P8-01/02 partial UI seams** — Brief links panel exposes access-checked metadata/previews
    but no inline capture thumbnail renderer; sketch shape editing is label/add/remove plus
    server/core coordinate validation/clamping; task dependencies in Brief remain a
    comma-separated node-id field rather than a new dependency table.
12. **P7-01 observability limitations** — logs are a bounded in-process ring buffer
    (`observability/logging.rs`; single-process, lost on restart); alert transition state is
    in-memory (no persisted alert/log tables in migrations).
13. **P4-06/P4-07 render manifest seam** — real adapter `design.render` completion validates
    job request id; rebuild completion aligns to worker-generated request id (documented
    cross-task follow-up to verify with real adapters end-to-end).

Owner cutover checklist: `docs/cutover/CUTOVER.md`; backup/restore: `docs/runbooks/backup-restore.md`;
desktop release: `docs/release/desktop.md`; mobile API spike: `docs/mobile/MOBILE_SPIKE.md`.
