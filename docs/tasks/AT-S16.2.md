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
review and target. Final persistence checks the lease again under lock.

A newer verified Git tip supersedes earlier unfinished observations, even if
the provider still returns a complete response for the old commit. A late
verification that already saw a newer tip cannot retire the current tip.
Within one commit, remember the highest observed run and attempt, including
a retry discovered during the final checks. Publication facts belong to that
attempt alone. A later successful build can cover previous tasks only through
verified local base or remote merge edges. An earlier deployment remains in
the timeline after replacement.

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
The [verification guide](../runbooks/goal-acceptance.md) describes the
separate verifier account and the approved checks.

See the [regression matrix](../TESTING.md#observed-alpha-delivery).
The isolated test provider uses synthetic data. A real forge version, owner
permissions, a trusted issuer and an approved first delivery require separate
verification before enabling automation.
