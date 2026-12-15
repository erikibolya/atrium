# Atrium v2 — Testing Policy

Every feature and bug fix ships with tests of its user-visible path and persisted state. No
feature without an automated test; no bug fix without a regression test that fails on old code.

## Test layers

1. **Core rule tests (`atrium-core`)** — pure unit/property tests for task/run transitions,
   fair-share allocation, failure classification, retry/review gates, knowledge rules, renderer
   manifest validation and annotation coordinate math. Deterministic, no DB/network, run fast.
2. **Contract tests (`atrium-contracts`)** — JSON round-trip, schema compatibility, event/API
   fixtures, adapter protocol versioning. Captured fixtures from real old apps where useful.
3. **Repository/DB tests (`atrium-server`)** — real Postgres (test container/fixture) for queue
   claims/leases (concurrency, SKIP LOCKED, stale recovery), transactions, auth tokens/sessions,
   ACL isolation, audit, migrations and artifact metadata. Every migration has an upgrade test.
4. **HTTP/API integration tests** — auth matrix (owner/manager/member/viewer/agent token/PAT,
   CSRF, scopes), upload limits, SSE reconnect/Last-Event-ID, error shapes.
5. **Worker/sandbox integration tests** — real process runner, worktree create/reuse/merge/conflict
   and cleanup; OpenCode adapter against a fake/real server; verify command isolation; renderer
   sandbox containment (path traversal, no network, secrets excluded, resource limits) and real
   adapter renders where CI allows.
6. **Desktop/capture UI tests** — Tauri/WebView component tests and browser e2e for extension:
   overlay annotation, drafts, capture upload, visual proof comparison; assert rendered text,
   geometry and persisted server state, not just handlers.
7. **End-to-end smoke** — vertical slice from project/task creation through worker run, verify,
   review, artifact persistence and realtime UI update. Runs in CI and against the local WSL
   worker before cutover.

## Security tests (required gates)

- Secrets never appear in prompts, events, logs, artifacts or error payloads.
- Authz: project isolation returns 404/403 consistently; agent tokens only worker routes; read-only
  PAT cannot mutate; expired/revoked tokens rejected; CSRF enforced on cookie mutations.
- Upload/artifact safety: MIME/size caps, symlink/path traversal denied, sanitized HTML/CSS/SVG,
  CSP on previews, no script execution.
- Worker/sandbox: host config/registry reads/writes denied; writes confined to worktree/artifact
  temp; renderer resource/time limits; path containment under configured roots.
- Failure classification: infrastructure failures do not consume task attempts or stop loops;
  review rejections with new signature auto-return; repeated signature/no-progress blocks.

## CI gates

- `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace` (unit + DB/integration; Postgres service in CI), extension tests,
  desktop build/test (Tauri checks), docs link/format checks.
- Full test suite may not be weakened or skipped to make CI pass; fix the cause or mark an
  explicit, documented flake quarantine with an issue and deadline.
- Each phase has acceptance criteria in `docs/PLAN.md`; a phase is not complete until its tests
  and docs are updated and the demo path works against a clean database.

## Local verification before reporting done

1. Run format/clippy/tests for touched crates/apps.
2. Run the clean-DB vertical smoke for the phase.
3. Update `docs/TESTING.md` / task evidence with new test names and any known limitations.
