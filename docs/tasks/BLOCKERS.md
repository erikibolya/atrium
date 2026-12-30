# Atrium v2 — owner/environment-gated blockers

Integration review, 2026-12-30. See [local checks and CI](../TESTING.md)
for reproducible tests. A passing fixture does not authorize distribution,
production data import or a change to a project's scheduling policy.

1. **P0-03 Docker Compose smoke — resolved 2026-12-30** on a local Linux engine.
   Verified [health, fixture creation and volume reuse](P0.md#p0-03-dev-infrastructure).
2. **P2-05/P2-08 OpenCode and P3-09 managed updates** — earlier WSL runs are
   historical evidence. The isolated Linux tests use OpenCode 2.5.1 and a
   local provider. WSL cancellation, usage and systemd recovery still need
   [live evidence](../../deploy/wsl/SMOKE_EVIDENCE.md). Keep managed updates
   off until an operator verifies HTTPS delivery, host restart and recovery
   of pending handoffs. Provision renderers and dependencies separately.
3. **P4-02 sandbox containment / P4-04/05 provisioning** — CI provisions
   Node 24, .NET 10, Chrome and bubblewrap. Validate the actual host's namespace,
   renderer and toolchain access separately before admitting its work.
4. **P5-02 derived media** — PNG previews and WebM contact sheets are opt-in.
   The standard control-plane image leaves the [isolated decoder](../runbooks/visual-decoder.md)
   unconfigured. Check the original independently. Container headers alone
   cannot establish every frame, FPS or streaming WebM duration.
5. **P5-05 Windows Capture** — keep `windows-recording` disabled by default.
   Follow [native acceptance](../runbooks/windows-capture.md) on Windows for
   WGC, H.264, WebView2, hotkey, focus, multi-monitor DPI and NTFS access.
   The synthetic picker and cross-target checks cover only part of this path.
6. **P5-03/P5-04 extension release** — private Chromium scenarios cover
   capture, playback, worker restart, retries, roles and discussions against
   PostgreSQL. Verify the packaged install on Chrome and Edge and approve
   `tabCapture`, `debugger` and the [privacy notice](../../apps/extension/PRIVACY.md)
   before distribution.
7. **P6-07 desktop release** — Linux x86_64 [0.1.8](../release/0.1.8.md)
   shipped separately. Windows remains on 0.1.6. A new build needs the
   [release checks](../release/desktop.md), signing, upgrade and clean-profile
   validation, including a real target WebView. Keep the saved Studio preview
   while native CSP blocks remote live frames.
8. **P8-03 live legacy import** — the [transfer tools](../../scripts/legacy-import/README.md)
   and server-side ID map are exercised with synthetic data. Review real source
   schemas, account mapping, restricted storage, omitted attachments and media
   before authorizing a transfer. Keep both old repositories read-only.
9. **P8-04 dogfooding / burn-in** — the [evidence checklist](../runbooks/dogfooding.md)
   calls for actual work, recovery and an owner-reviewed decision to retire
   the fallback. Preserve queued work and project loop states on deployment.
10. **P8-05 release and archive** — inventory [identity](../release/identity.md),
    [assets](../release/asset-notices.md), [Rust](../release/rust-notices.md)
    and [web dependencies](../release/web-notices.md) before publishing.
    Outstanding licensing and brand decisions block public binary releases.
    Signing, promotion, domain changes and archival require owner approval.
11. **P8-02 Brief previews — resolved in local tests.** Verify artifact identity,
    digest, access revocation and revision-bound decisions with the
    [Brief tests](P8.md#p8-02-knowledgevisual-links). Knowledge approval is separate.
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
15. **P9-02b and protected delivery** — the [no-progress policy](P9-02b.md)
    is awaiting an owner decision. Keep protected branch and deployment
    approvals separate from visual acknowledgement and scheduling.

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
- **CI toolchain provisioning** — see item 3 for the hosted test requirements.

Owner cutover checklist: `docs/cutover/CUTOVER.md`; backup/restore: `docs/runbooks/backup-restore.md`;
desktop release: `docs/release/desktop.md`; mobile API spike: `docs/mobile/MOBILE_SPIKE.md`.
