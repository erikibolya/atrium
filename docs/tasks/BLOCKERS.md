# Atrium v2 — owner/environment-gated blockers

Update 2026-12-19 (second pass after technical follow-ups on `dev`; production server remains
`64ac753`). These items are not fabricated: each entry separates what is shipped/tested from
what remains open.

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
3. **P4-02 sandbox containment / P4-04/05 CI provisioning** — the CI Rust job in
   `.github/workflows/ci.yml` now provisions Node 24, the .NET 10 SDK and `bubblewrap` so the
   real Playwright/Blazor/bubblewrap adapter tests can execute instead of skipping; the real
   Chrome/.NET fixture renders pass locally (`p4_04_playwright_web` 6 tests,
   `p4_05_blazor_static` 5 tests), and this needs verification on the next pushed CI run.
   Docker/container sandbox containment remains local/owner-environment only.
4. **P5-02 derived media jobs** — thumbnail/contact-sheet derivation returns typed
   `derivation.status = "unavailable"` (`derivation_not_configured`); no fake derivatives. The
   server image has no bounded image/video decoder pipeline (or ffmpeg for video contact sheets)
   yet; implementing this remains a separate feature slice.
5. **P5-05 real Windows capture backend / clean-profile smoke** — native Windows screen/region/
   window capture (GDI `BitBlt`/`PrintWindow`) and global hotkeys (`RegisterHotKey`) are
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
11. **P8-02 inline capture thumbnail in Brief links** — Brief links panel shows access-checked
    metadata/excerpts; binary artifact preview bytes are not wired through the JSON-only Brief
    transport, so there is no inline capture thumbnail renderer yet. Brief conversion now
    persists real `task_dependencies` edges (topologically created) and the sketch/dependency
    editors cover geometry and structured add/remove (see Resolved below).
12. **P7-01 observability limitations (accepted P7-01 design decision)** — bounded in-process log
    ring (`observability/logging.rs`, lost on restart) and in-memory alert transition state
    remain by the P7-01 spec decision; optional persisted alert state and external log sink are
    not implemented (no unbounded DB logging).
13. **P9-14/P9-15 coordinated rollout** — prepare the owner-operated verifier, approved probes
    and an isolated test tenant before draining older workers and upgrading to plan schema 2.
    New goals with no matching probe stay blocked after merge. Verify live import, loss of
    access and recovery using the [acceptance runbook](../runbooks/goal-acceptance.md).
14. **P9-05b physical disk monitoring** — the host sampler, optional WSL mirror and TRIM need
    operator approval. Check fresh host readings and recovery in Ops after enabling them.
    See [worker deployment](../../deploy/worker/README.md#disk-space-and-compiler-cache).

## Resolved since the 2026-12-16 snapshot

- **P4-06/P4-07 render manifest request-id seam** — `DesignRenderCommandPayload` now carries an
  optional `request_id`; the server puts the render job request id into the payload while
  keeping the plan hash stable (request id excluded); the worker echoes it in the manifest;
  `design/worker.rs` and `preview/rebuild.rs` validate strictly against the job request id
  (the previous rebuild manifest-id alignment workaround was removed). Covered by contracts
  `worker_protocol`/`schema_export`, worker `p4_02_worker_render`, and server
  `p4_06_http`/`p4_07_rebuild_http` tests.
- **Goal completion reconciliation** — P9-14 updates the original `child_closed` handling.
  The last closed child triggers acceptance of the original request. A cancelled or deleted
  child leaves the parent blocked. Only a complete set of independent checks can close it
  (`p9_14_goal_reconcile_db`, `p9_06_intake_orchestrator_http`).
- **P8-01/P8-02 dependency edges and editors** — Brief conversion creates structured
  `task_dependencies` edges for selected draft dependencies (plus the readable dependency
  summary); sketch shape geometry editing and a structured dependency add/remove editor are in
  the desktop Brief UI (`p8_01_brief.test.tsx`).
- **CI toolchain provisioning** — Rust CI installs Node 24, .NET 10 SDK and bubblewrap (pending
  next pushed CI verification; see item 3).

Owner cutover checklist: `docs/cutover/CUTOVER.md`; backup/restore: `docs/runbooks/backup-restore.md`;
desktop release: `docs/release/desktop.md`; mobile API spike: `docs/mobile/MOBILE_SPIKE.md`.
