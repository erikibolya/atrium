# Verify a prepared implementation commit

Use this for trusted local work on one implementation leaf. Project verification executes
repository code. Check the commit and the project's configured verify command first. The
ticket is a human reference, never fetched, executed, or used as verification evidence.

1. Prepare `atrium/task-<task UUID>` in the worker's **local project repository**. Commit all
   changes on that branch. The current local default branch must be a strict ancestor.
   Record `git rev-parse --verify refs/heads/atrium/task-<task UUID>^{commit}`. Leave the task
   branch checked out nowhere. Do not remove a worktree someone else is using.
2. Ensure eligible workers see the same Git refs. Upgrade the server and workers together;
   the worker advertises `verify-existing-v1`. No branch, repository, worker or command
   override is accepted. A queued ordinary run can be converted only before its first claim.
3. Use an owner or project manager session with CSRF, or a writable PAT of such an account
   scoped to the project and team with `project:write`, `task:write`, `task:queue` and
   `task:review`. Read the current task revision and POST to
   `/api/v1/tasks/{id}/verify-existing` with `Content-Type: application/json`:

   ```json
   {
     "expected_revision": 7,
     "commit_sha": "0123456789abcdef0123456789abcdef01234567",
     "evidence_ref": "ticket:123"
   }
   ```

   Replace all example values. Use 40 or 64 lowercase hex characters, never an abbreviated
   or null id. Use `ticket:` followed by 1–18 decimal digits without leading zeros. Never
   include credentials. `200` returns `command_id` and `replayed`; identical submissions
   while queued share one command, reservation and `task.verify_existing` audit entry.
   Check task state before retrying after a conflict. Resolve pending approval, blocked
   tasks, pending escalation, unresolved prerequisites and exhausted budgets first.
4. The worker creates a new run checkout without syncing or committing. It runs the configured
   verify command and invokes only the reviewer. Inspect the run's real evidence and SHA.
   Approve via the usual human review surface (autonomy review for autonomy-linked tasks).
   Approval queues `merge_run`; only confirmed merge completion can set Done.

## Starting one prepared task while paused

The task endpoint requires an active loop that permits the task. While paused or stopped,
use `POST /api/v1/projects/{project_id}/loop/resume` for a single **Ready** implementation.
The operator must also have project-wide loop management and `task:read` access. Supply
the current loop revision outside `verify_existing`, and the current task revision inside.
Set a future UTC deadline at most 24 hours away. Replace the illustrative values below.

```json
{
  "expected_revision": 12,
  "only_task_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03",
  "deadline_at": "2027-01-01T10:30:00.000Z",
  "verify_existing": {
    "expected_revision": 7,
    "commit_sha": "0123456789abcdef0123456789abcdef01234567",
    "evidence_ref": "ticket:123"
  }
}
```

The loop selection, deadline, command, reservation and audits commit together. Invalid
admission rolls back the entire request. A concurrent change to the loop, command or task
returns `409`. Refresh the loop and task before resubmitting. A normal resume preserves
the selection and its absolute deadline across pauses and restarts. To set a new deadline
select the task again with the latest revision. To restore all work, pause or stop first.
An interactive manager, owner or admin must submit `resume_all_tasks: true`, the current
revision and an explicit future `deadline_at` within one hour. This also applies if the
selected task has disappeared. A PAT cannot clear the restriction. The next supervisor
tick pauses the restricted loop when the task completes, blocks or disappears.

Both entry points check the original session or PAT after the audit and funding writes.
The commit must still fit the UTC budget day, the original reservation, the schedule,
the loop deadline and the retention period of every required Design reference. A late
failure rolls back the pin and any accompanying loop selection together.

The pin is stored in the durable command payload. Recreating work after budget or lease
recovery must preserve it. Verify and review failures require human attention. Never force
the branch or change the default branch during review. If the task head changes, the merge
worker refuses the mismatched head. Investigate dirty worktrees locally before recovery.

## Operational limits

- Admission accepts Backlog and Ready only. Resolve protected blocks via the existing recovery
  workflow. A recovered, unclaimed command inherits the pin; a manager can submit a new pin
  against the new revision before claim. A regular queue request does not clear a pin.
- The normal assignment, worker capacity and conservative whole-run estimate still apply.
  Only reviewer usage is billed. The wire format carries reviewer metering under
  `agent.stats.ai_usage.reviewer` without a builder session, model or duration.
- A replay validates current membership, scope, task revision, dependencies,
  selection, verification settings and budget again. A missing or expired
  reservation, a newly exceeded limit or missing Design evidence prevents
  admission. A failed single-task resume rolls back the loop selection and
  deadline as well. Inspect the active command, estimate and hold before
  trying again. Repeating the request cannot grant another attempt.
- For a Design implementation, restore the selected files and the required
  Capture source. The queued pin can survive a suspension. The server binds
  the evidence to the run on claim. A change to reviewed content requires
  fresh verification and review. See [Design recovery](Design-previews.md#what-happens-to-an-existing-implementation).
- A human must approve this path even in a full-autonomy project. The decision records
  `approved_head`, `approved_base` and the fingerprint of the target and effective
  verification command. The command text stays out of the admission audit. An incompatible
  change before claim cancels the queued work and blocks the task. During execution, edits
  to the check or target are refused. Both run and merge require a compatible worker.
- The merge service checks the local branch under lock and merges by SHA only against the
  verified base. If the default branch advances, re-prepare and verify against that version.
  Recovery can recognize an already integrated commit without applying the change twice.
- After verification, the worker checks the original Git registration, both heads, lock
  files and cleanliness under the same locks for completion and lease loss. If a lease
  expires during cleanup, the worker can send observed usage immediately. A replacement
  on the same worker waits until cleanup finishes. A confirmed exit during reviewer
  startup permits a retry. An unconfirmed exit leaves the checkout in place for
  inspection, blocks approval and rules out a second prompt for a malformed verdict.
- Upgrade every server instance before accepting pins. Do not roll back to a server that
  ignores command metadata with outstanding adopted tasks. The server relies on trusted,
  scoped workers for the local Git operations and their results.

## Local verification

On PostgreSQL 17.12, the `verify_existing::` tests in `at_s02_worker_server_e2e`
and the pending escalation test in `at_s05_escalation_db` passed. They use local HTTP,
a synthetic Git repository, `WorkerRuntime` and
`FakeRuntime` only for model responses. Checks cover scopes and CSRF, revision and input
validation, budget and admission gates, queued conversion and replay, lease recovery,
legacy-worker exclusion, missing ancestry, wrong SHA, occupied dirty checkout, failing verify,
review rejection or mutation, transaction rollback, configuration changes and branch
substitution after human approval. The successful cases check persisted approval, one
reviewer charge, two quota boundaries, Git ancestry, file contents and final task state.
`p2_06_worker_merge` checks the verified base and idempotent retry. `at_s15_modulator`
checks that only the reviewer runs, with no programmer plugin even in enforce mode.

Run `cargo test --locked -p atrium-server --test at_s02_worker_server_e2e -- verify_existing::released`
with `TEST_DATABASE_URL` set to an isolated PostgreSQL 17 server with database creation rights.
The test starts on schema version 45 with a paused loop, five prior rejections, one Backlog
parent and 24 queued commands. It migrates the database, selects the lowest-priority command,
checks the actual review prompt, verifies no merge is possible before approval, and checks
the merged Git tree, both task states, remaining queue, supervisor pause and reservation release.
Its short Git check verifies a tracked evidence file. Run the project's complete verification
command separately before relying on the change.

By default the fixture creates a two-parent commit with oversized unchanged context.
To repeat the recorded Settings regression locally, `ATRIUM_TEST_THEME_BUNDLE` may point
to the absolute path of a trusted full bundle containing `fix/theme-review-evidence` and
the pinned commits in `verify_existing/released.rs`. The fixture imports the bundle only
into its disposable repository. Keep the bundle private. The reviewer response and human
decision are scripted in this test; live approval is still required.
