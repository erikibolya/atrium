# AT-S16.1 — Reviewed changes through a protected Gitea branch

The project owner can choose a Gitea pull request for future reviewed changes.
An unset `settings.checkout_sync` keeps direct synchronization. Enabling the
new path does not reprocess old jobs or configure any environment. See the
[operator guide](../runbooks/environments.md#protected-gitea-checkout).

## What counts as synchronized

1. A successful implementation run has a clean verify and an independent
   approval of its exact base and head. A later human approval can authorize
   the merge. A human approval alone is insufficient. A prepared change can
   omit its builder only when admitted through existing-commit verification.
2. The merge transaction creates one job per project, run and merge SHA.
   Migrations 0090 and 0091 retain the chosen destination, branch, reviewed
   parents, PR identity, local and remote commits, and verification time.
   Migration 0100 checks the ordered audit events for that job. The original
   request binds the repository, project, task, run, branch, merge, reviewed
   parents and publication policy. Losing the job or changing its lookup key
   cannot create a second job for that merge. Old direct jobs retain their
   result replay format.
3. Before handing out a lease the server verifies scope, current project
   settings, approval and the server-side credential binding. Only a worker
   advertising `protected_integration_v1` on this claim may run either phase.
   The worker checks both origin URLs, repository history and the merge tree
   before publishing the local merge to a deterministic integration branch.
4. The server discovers the existing PR, or creates one after complete
   discovery. A fork cannot stand in for the project. Restart and replay must
   not produce a second PR. A native merge request requires explicit opt-in,
   pins the head and cannot override Gitea's branch protection. The job waits
   for the actual merge; a rejected request or open PR leaves it pending.
5. After Gitea reports the merged PR, a new worker lease fetches the base.
   The approved local commit must be in the actual remote merge, and that
   merge must be in the fetched base. Only then can checkout succeed. The
   remote merge and the observed tip can differ. The PR receipt is checked
   before polling. The server's merge observation must match both before a
   verify lease is issued and when its result arrives. Discovery of an
   already merged PR skips the wait and still requires Git verification.

## Ordering, interruption and recovery

When the reviewed base is another queued, running or pending local merge on
the same project branch, the child waits without taking a lease. Its parent's
verification and unrelated work remain eligible. Git checks the actual history
again even after the preceding job finishes.

An edit to the project, review or credential binding defers the claim or
poll without charging an attempt or contacting the forge. The same worker
request can claim an independent job. For a temporary conflict on result
delivery the worker resends the identical report under its existing lease.
Once the edit commits, authorization is evaluated again, including the last
independent approval.

Authorization is tied to the worker token presented with the HTTP request.
After reading the body and acquiring the job lock, verify the token digest,
registration, `worker:execute`, project grant and absence of team restrictions.
The claim can recover expired jobs only for projects authorized both at entry
and in the transaction. A result or replay that loses access discloses no job.
A busy grant defers the claim. Retry the original report only on an explicit
[temporary delivery conflict](lease-delivery.md#temporary-delivery-conflicts).
The wait, HTTP request and Git operation share the original lease deadline.

The lease ends at the earlier of the token expiry and the checkout deadline.
Recheck time after writing the audit, including when a failed result would
schedule a retry. Each Gitea request in a worker report, including each page,
PR creation and optional native merge, needs time remaining under the lease
and the reporting token. A PR already created at the forge can survive a
local rollback. Recovery must discover it before considering a new PR.

During a project or deploy drain, hold new Git leases and PR reconciliation.
Serialize publication of the lease with the drain after writing the claim
audit. If the drain wins, roll back the attempt and audit. Count a published
Git lease until completion or expiry. A worker entering `draining` can still
submit an authorized result. A revoked worker cannot. A worker in `draining`,
`offline` or `updating` receives no new checkout. The heartbeat must remain
fresh through the claim audit. A later heartbeat gap leaves the existing
lease deadline unchanged.

Scheduling a signed worker update removes that worker from available capacity
and stops new command and Git claims. Registration and heartbeat return
`update` while the job is active. The server withholds the signed job until
both lease types have ended. It checks `worker:update` again before committing
each dispatch or report. A worker must have claimed the job and confirmed
that it drained before installation can be recorded. A terminal report
releases the scheduling restriction; ordinary worker and drain checks still apply.
The [worker handoff](lease-delivery.md#maintenance-and-worker-handoff) also
prevents the original process from taking another checkout until its terminal
receipt has been acknowledged.

The claim audit identifies the worker and the attempt under the original
retry limit. The current row must agree with the latest transition, including
the retry time and intermediate result. A previous lease cannot be rolled
back to an unclaimed job. A different worker can verify the same merge
after a recorded infrastructure retry.

If the recorded lease no longer matches the audit, expiry recovery and a
failure or skip report put the checkout in `needs_attention` with
`sync_target_changed`. The server invalidates the lease credential while
retaining the worker identity. A late report cannot replace that decision.
An ordinary infrastructure failure at the retry limit also closes the lease.

The worker measures the time between the server's lease issue and expiry
timestamps on a monotonic clock, including the claim round trip, lock waits,
Git commands and result delivery. A cancelled operation can leave a completed
remote write with no recorded result. Recovery must inspect the exact ref and
PR before proceeding. A worker claim can recover only its granted projects;
the server sweep also recovers leases when all workers are offline.
An interrupted checkout cannot establish whether the remote changed. The
failure event records that uncertainty. Cancellation also interrupts a long
server-requested wait between result submissions.

An older credential-bearing repository URL is withheld from project reads and
checkout history. Such a delivery needs attention before its first claim.
Replace the URL with a credential-free destination and rotate any exposed
credential. A normal SSH login such as `ssh://git@host:2222/org/repo.git`
remains usable. Changing the URL does not replay a failed delivery.

Keep the task, run and repository together while delivery is pending. Reject
soft and permanent deletion of the task or project while a job is queued,
running or awaiting a merge. Reject changes to the destination or policy and
project archival under a running lease.

## Regression evidence

Prior review identified three gaps. Local Git reproduced a modified merge
tree hidden by replacement objects and an unexpected recursive submodule
push. The isolated provider returned another PR number for the same branch
and commit and the server accepted it. The tests now exercise these cases
through real Git and through Axum with PostgreSQL 17 and a loopback HTTP
provider. They also cover missing permissions, expired or changed evidence,
legacy workers, concurrent project changes, preview-only isolation and
conflicting worker results. See [the test inventory](../TESTING.md#protected-checkout).

The tests use disposable repositories and synthetic credentials. Independent
review and a separately authorized rollout are still required. New policies,
worker permissions and a first real automatic delivery are outside the local
verification. Never promote a rejected run, extend its budget or retroactively
infer missing approval evidence from a successful Git push.
