# AT-S16.2 — Follow an existing push workflow to alpha

**Scope:** local implementation and verification. [AT-S16.1](AT-S16.1.md)
provides the Git proof. The project owner controls activation separately in
AT-S16.3. No binding, environment, service or historical job is created by
installing migration 0092. See [owner setup](../runbooks/environments.md#observe-a-push-to-alpha).

## What the Hub should show

| Evidence available | Hub result |
|---|---|
| Approved local build, PR checks only | No automatic alpha confirmation. Wait for the worker to verify the merged PR against the fetched `dev` branch. |
| Verified merge at the tip | Push checks, using the full remote SHA. Ignore other events, forks, workflows and branches. |
| Completed push run | Check the unique publish job for the same run, attempt, branch and SHA. A skipped job or a successful test job cannot establish publication. |
| Signed publication | Show the registry digest and wait until the running digest matches it. |
| Matching running image | Check the configured readiness endpoint and obtain a fresh second signed reading. Recheck the workflow, publish job and branch before confirming. |
| Complete proof | One `succeeded` deployment and one `push_confirmed` timeline entry. The current snapshot changes atomically. |
| Incomplete or contradictory proof | Show the stage and reason, with a link to the observed attempt when known. Retain the last confirmed snapshot at this destination. |

## Interruption and ordering

The checkout transaction records one observation per environment and job.
Every observed transition has a project event and audit record. Repeating an
unchanged result does not create another event. Only the server reads the
provider. A slow response holds no database transaction. A short lease allows
recovery after a crash. Each additional GET checks the current authorization,
review, target, poll ID and original deadline. Extending the deadline in
storage invalidates the poll. The observer locks the row again before saving.
After recording the timeline and audit, it compares the stored observation
with the row returned by the update and revalidates the grants, Git evidence,
confirmed deployment and deadline. Any mismatch rolls back the transaction.
The next eligible poll starts with fresh evidence.

Deploy and project drains stop new observations. A poll already in progress
can finish under its original lease. Its deadline uses the database clock.
The supervisor counts this lease until completion or expiry. During a deploy
drain it also waits for automatic provider and PR transactions to commit or
roll back before emitting the completion event.
Ops counts projects once across command, Git and observation leases. Check
that the same maintenance window is active, drained and within its deadline
before proceeding. A replaced window requires a new confirmation.

A newer verified Git tip supersedes earlier unfinished observations, even if
the provider still returns a complete response for the old commit. A late
verification that already saw a newer tip cannot retire the current tip.
Within one commit, remember the highest observed run and attempt, including
a retry discovered during the final checks. Publication facts belong to that
attempt alone. A later successful build can cover previous tasks only through
verified local base or remote merge edges. An earlier deployment remains in
the timeline after replacement.

Migration 0100 checks each checkout in this chain against the original request,
worker claims, retries, PR merge and worker completion. A changed predecessor
removes its contribution to the build. A changed tip, dispatch key, workflow attempt URL or duplicate
confirmation removes the live indication for the entire deployment. The
timeline remains available for investigation.

When a checkout, approval, project or authorization is being edited, the
observer leaves the observation for a later sweep. It does not record a
provider failure or change the last confirmed version.

An isolated Design selection and a live observation lease are mutually
exclusive. Disabling observation invalidates ongoing reads. Revoking and
restoring a grant at the same endpoint requires a new poll. Outages do not
start builds or consume task attempts. The observer has no dispatch, cancel,
rollback, container or registry write operation.

## Acceptance boundary

The original request keeps its local `build_commit` and `required_commits`.
For a service check, the CLI measures `deployment_commit` on the confirmed
environment. When the two differ, the verifier must also prove inclusion of
the original build. Missing ancestry, a replacement deployment or unavailable
service blocks acceptance. A confirmed alpha alone cannot complete a goal.
While recording a report, the server holds the contributing checkouts, tasks,
runs and review decisions. A concurrent edit returns HTTP 409 and leaves the
report and acceptance unchanged.
The [verification guide](../runbooks/goal-acceptance.md) describes the
separate verifier account and the approved checks.

See the [regression matrix](../TESTING.md#observed-alpha-delivery).
The isolated test provider uses synthetic data. A real forge version, owner
permissions, a trusted issuer and an approved first delivery require separate
verification before enabling automation.
