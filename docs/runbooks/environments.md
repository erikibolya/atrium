# Environment Management runbook (AT-S16)

Atrium environments connect a project to real alpha, beta, production or custom deployment lanes.
A task is never "deployed" just because it is `done`: the task deployment projection only reports
`deployed: true` when the environment's **current snapshot** (`environments.current_deployment_id`)
is a provider/CI-confirmed `succeeded` deployment that includes the task and checkout sync is not
in `needs_attention`. Superseded or rolled-back deployments never count as currently deployed.

## Concepts

| Concept | Meaning |
|---|---|
| `alpha` | Automatic lane for unprotected environments. Only an exact reviewed merge commit whose confirmed checkout sync targeted the project's non-protected default branch (and matches the environment's configured target branch, when set) triggers an idempotent provider dispatch. The sync job's task must be Done or awaiting [goal acceptance](goal-acceptance.md) of this exact build. Its merge run must have succeeded with `verify_exit_code = 0` and latest `approve` review evidence; missing or rejected evidence prevents immediate and deferred deployment. |
| `beta` | Selective/manual lane. Fed by an immutable candidate manifest selecting done tasks with exact merge commits, passing tests and no conflicts. Candidate freeze asks the beta environment's provider/CI adapter to **compose and test the actual selected task tree** (base/head source commits from persisted runs, never an individual task merge commit that may contain unselected predecessors) before persisting the candidate. The server independently re-verifies persisted run verification (`verify_exit_code = 0`), the latest approved review decision, selective merge-history prerequisites, no conflicts, passing composed-candidate tests and the exact composed commit SHA, tree SHA and immutable `sha256:` artifact digest plus exact source commits; client `tests_passed=true` alone is never enough and composition conflicts/tests failures/mismatched or missing identity are rejected with no candidate/deployment persisted and zero deployment dispatch. A selected task requires every merged predecessor its task branch was based on (its recorded run `base_commit` equals an earlier task's merge or head commit, transitively). An independent later task whose base shares the proven persisted project baseline (the earliest merged task's recorded base commit) may be selected and deployed alone without selecting unrelated earlier tasks; a task whose branch base is neither that proven baseline nor a selected predecessor's merge/head commit fails closed as `candidate baseline is not a proven persisted commit`, and selecting only a dependent task (or a noncontiguous/gapped selection such as A + C without B where C depends on B) or a conflicting/duplicate selection is rejected before any deployment or provider dispatch. The provider/CI composition report must echo the exact proven `base_commit` and `verified_ancestors` containing the baseline plus every selected task head commit; missing/mismatched baseline or unverified ancestry rejects candidate creation with no persisted candidate/deployment and zero provider deployment dispatch. Legacy/unknown `base_commit`/`head_commit` rows fail closed and require recorded composition evidence. Beta promotion, production approval and rollback all use the frozen composed commit/tree/artifact identity; task summary entries reflect only the selected tasks in that composed candidate. There is no fixed lifetime task-count ceiling for a candidate: SSE event task attributions are bounded while full manifests stay durable, and the desktop done-task picker follows board cursors so tasks beyond the first 100 remain selectable. |
| `custom` | Project-defined environment using the same manual/idempotent deployment machinery. |
| `production` | Protected, approval-only lane. Never automatic. Requires an explicit human owner/manager confirmation with a reason, targeting the latest succeeded stable beta snapshot; rollback targets a previous succeeded production-provenance deployment. Production kind is immutable: no environment can be reclassified into or out of production (create a dedicated production environment instead). |
| `environment_candidates` | Frozen immutable manifests with canonical SHA-256 digest, exact composed commit SHA, tree SHA, immutable artifact digest (`request_digest`, `composed_commit_sha`, `composition_tree_sha`, `artifact_digest`, `composition_provider`) and task/merge/base/head commit links. |
| `environment_deployments` | Durable deployment records with exact commit/tag, idempotency key, immutable snapshot, redacted error, provider handle (non-secret, bound to the exact dispatch) and confirmed commit/tag. |
| `environment_pending_alpha_deployments` | All eligible direct checkouts, including the first one on an idle alpha. Each environment processes its commits in `queue_seq` order after the sync transaction commits. |
| `environment_push_observations` | [Read-only alternative for an existing push pipeline](#observe-a-push-to-alpha). Records delivery progress starting with a protected Git verification. Only a complete signed proof with a successful independent readiness check creates a deployment. |
| `environment_dispatch_claims` | Durable provider dispatch intents keyed by `(environment_id, idempotency_key)` and committed autonomously before the provider request, so a later transaction/commit failure can never replay the external trigger. Contains non-secret identifiers only. |
| `environment_production_approvals` | Append-only rows recording each distinct human production approver (unique per deployment/approver) so `required_approvals > 1` cannot be satisfied by repeating one account. |
| `environment_secret_bindings` | Owner/admin-authorized `(project, provider, secret_ref, destination)` bindings. Stores non-secret references and normalized destinations only; a provider secret is never resolved for another project or unbound destination. |
| `environment_deployment_events` | Append-only timeline (mutation triggers forbid UPDATE/DELETE/TRUNCATE). |

## Permissions

- `viewer` / `tester`: read environments, deployments, candidates, production target and task
  deployment summary (`environment:read` or `project:read` for project-scoped PATs).
- `member`: additionally trigger/cancel/refresh non-production deployments and create/promote beta
  candidates (`environment:deploy`).
- `manager` / global `owner`/`admin`: manage environment configuration/provider references
  (`environment:manage`), approve production deployments, production refresh/cancel and protected
  rollbacks (`environment:approve`; **human browser session only** — scoped PATs, including
  deploy-only and approve-scoped PATs, worker/agent tokens and automated actors are rejected for
  production approval, production refresh/cancel and production rollback). Non-production
  refresh/cancel still requires the member deploy rights above (`environment:deploy`).
- Worker/agent tokens are rejected for all environment routes. Read-only PATs cannot mutate.
- Only a signed-in global owner can configure, disable or remove an observing
  environment or grant/revoke its `push_evidence` binding. A scoped PAT cannot
  stand in for the owner. Team-limited tokens cannot inspect project-wide environments.

## Configuring an environment

Use a whole number for sort order (−2147483648 to 2147483647) and a whole number
from 1 to 10 for production approvals. During editing, the Hub keeps the revision
you opened. If another editor saves first, reload and review the new settings before
submitting. Check the returned provider configuration, including options hidden by
the form. **Delete** requires an empty deployment history, no queued alpha delivery
and no unresolved provider request. If one appears during confirmation, close the
dialog and refresh. Check `pending_alpha` and `unresolved_dispatch` even when the
timeline is empty. The API confirms deletion with HTTP 204.

1. Open the project Hub → **Environments / Prostředí** → **Add environment / Přidat prostředí**.
2. Choose kind (`alpha`, `beta`, `production`, `custom`), URL, target branch/tag and policy.
   Production is forced protected and approval-only; `main`/`master` branch targets are rejected.
   `approval` policy is implemented only for production; alpha/beta/custom accept `manual` (alpha
   also accepts `auto`) and reject `approval` (`422 validation_failed` on create, `409 conflict` on
   update). Existing environment kinds cannot cross the production boundary: creation as
   `production` is required, production cannot be downgraded, and migration 0063 additionally
   enforces this with a database trigger so even a direct persistence write cannot reclassify
   into or out of production.
3. Choose an operational provider: `gitea_actions` (base URL, repository, workflow, ref, optional
   `candidate_workflow` defaulting to `candidate.yml`, image repository, status/cancel via the
   real HTTP transport) or `generic_webhook` (webhook URL, **required** status URL for provider/CI
   confirmation, optional cancel URL and image repository; all exposed in the desktop form).
   Every operational webhook must have a working confirmation path: a `generic_webhook` config
   without `status_url` is rejected with `422 validation_failed` (`status_url`) and never
   dispatched, and the status URL must also be owner-authorized/bound like the webhook URL.
   Editing an existing environment preserves
   provider options not shown in the form (for example `candidate_workflow`) and alias-based
   destination keys (`gitea_url`/`url`) when only unrelated fields such as the name change; the
   form loads alias destinations and only rewrites them when the destination itself is edited.
   The deterministic `fake` provider is
   test-only and is rejected by the default server registry (tests opt in explicitly with
   `EnvironmentProviderRegistry::with_fake`, which is fully isolated: no real HTTP transport, no
   environment secret resolution; `fake_outcome` can select
   `succeed|fail|pending|mismatch|deploying|cancel|missing_digest|mismatch_digest` and
   `fake_candidate_outcome` can select
   `succeed|conflict|tests_failed|fail|mismatch_sources|missing_identity|wrong_base|missing_base|unverified_ancestry` for composition tests).
   Candidate composition uses the same provider secret binding/destination checks as deployment:
   Gitea dispatches the signed candidate workflow with base/task source commits and requires the
   run to report the exact composed commit, tree, artifact digest, source commits and passing
   tests; generic webhook posts a signed `candidate.compose` event and expects that synchronous
   report. Conflicts, failed tests, mismatched source commits or missing identity reject candidate
   creation before any candidate/deployment row or deployment provider dispatch.
4. Put only a **secret reference** in `secret_ref` (`secret://...`, `env://...`, `vault://...`,
   `ref://...`). Raw tokens/passwords/bearer values, credential-bearing or sensitive-query URLs and
   unknown keys in provider config are rejected with `422 validation_failed`
   (`forbidden_secret` / `invalid_value`) and are never echoed, persisted, logged or emitted in
   events/audits.
5. An active global `owner`/`admin` must authorize the exact secret reference for the project and
   destination before an environment using `secret_ref` can be created or updated. Register the
   binding through `POST /api/v1/projects/{project_id}/environment-secret-bindings` with
   `provider` (`gitea_actions`, `generic_webhook` or owner-only `push_evidence`), `secret_ref` and `destination`:
   - Gitea destination is `<base_url>/<repository>` (for example
     `https://gitea.example.invalid/atrium/orchid`);
   - generic webhook requires one binding for each configured URL (`webhook_url` and the
     required `status_url`, plus `cancel_url` when present).
   - `push_evidence` binds the signing key reference to the exact evidence endpoint.
   - URL alias fields (`base_url`/`gitea_url`, `webhook_url`/`url`) must resolve to the same
     normalized URL; conflicting aliases are rejected with `422 validation_failed`
     (`conflicting_url_aliases`) before persistence or dispatch so an owner-authorized binding
     for one alias can never send the secret to another destination. Trigger, poll, cancel and
     candidate composition all re-validate aliases before resolving secrets or touching the
     transport, so even a stale/tampered persisted config fails closed with zero outbound
     requests. This includes mixed-case alias key variants (`Gitea_Url`, `URL`, `STATUS_URL`,
     `CANCEL_URL`): regression tests assert only the original authorized URL is ever recorded and
     cancel/refresh/trigger make no additional outbound request to an unauthorized destination.
   `GET .../environment-secret-bindings` lists bindings (references only) and
   `DELETE .../environment-secret-bindings/{binding_id}` revokes one (audited). Project managers
   cannot create or delete bindings, cannot reuse another project's binding, and cannot point an
   environment at an unbound destination (`422 validation_failed`, code
   `secret_binding_required`). Every dispatch, refresh and cancel re-checks that the binding still
   exists and was granted by an active global owner/admin; revocation or destination tampering
   fails closed with `secret_binding_denied` before any provider request. Bindings contain no
   secret values.
6. The provider adapter owns the actual owner-side secret; Atrium stores only the reference in
   `environments.provider_config` and a non-secret dispatch handle (never the reference or secret).
   Provider adapters also require the matching owner-authorized binding in the request before
   resolving a secret, so an unbound project/destination can never reach the transport.
   The default secret resolver only resolves namespaced process variables:
   `env://ATRIUM_SECRET_<NAME>` / `env://ATRIUM_REF_<NAME>`, `secret://path/name` from
   `ATRIUM_SECRET_<NORMALIZED_PATH>`, and `ref://name` from `ATRIUM_REF_<NORMALIZED_NAME>`.
   Arbitrary process variables such as `env://DATABASE_URL` are refused, and `vault://` fails
   closed until an owner-side vault resolver is wired. Triggers, status polls, cancels and
   rollbacks use the real HTTP transport (`ReqwestHttpTransport`, rustls, no redirects/proxies)
   and fail closed when unavailable. Poll/cancel requests verify the persisted dispatch handle
   still targets the configured base URL/repository/workflow/ref (Gitea) or webhook/status/cancel
   URLs (generic webhook) before resolving/sending credentials or HMAC-signed requests; changing a
   provider destination while a deployment is in flight fails closed with
   `dispatch_handle_mismatch` (or `status_url` invalid config) instead of forwarding the secret to
   the new destination. Current deployment evidence is likewise bound to the immutable dispatch
   identity and the environment's configured destination: editing provider configuration to a
   different destination clears the persisted `current_deployment_id` in the same transaction, so
   environment views, task deployment summaries and production targets never present the old
   destination's deployment as currently live. Every environment PATCH audits all mutable fields in
   `changed_fields` with safe before/after `changes`, including any invalidated current deployment.
   Production lane kind is immutable (API and PostgreSQL trigger), production accepts only the
   explicit `approval` policy with `protected = true` (relaxing to `manual`/`auto` or
   `protected = false` is rejected), and `approval` policy is rejected on alpha/beta/custom lanes.

## Protected Gitea checkout

Use this only after the owner has approved the project and automation scope.
Keep `dev` protected on the forge with the actual required CI checks, no force
push, no direct writes and no admin exemption for the integration account.
Set the repository to keep the integration branch through verification. Use
a merge commit or fast-forward that preserves the reviewed SHA. Squash and
rebase cannot provide the required ancestry.

1. Upgrade the server first (including migrations 0090, 0091 and 0100), then the designated
   worker. Drain previous leases first. Check the same project, `dev` default
   and exact fetch and push `origin` on the worker. Use Git 2.38+ for changes
   with a moving base. The worker needs Git read and write to the integration
   prefix only. Limit its agent token to the project, without a team filter.
   Legacy workers remain eligible for direct jobs only.
2. Use a separate server credential with repository PR read/create permission
   and merge permission only when approved. A signed-in owner/admin registers
   an environment secret binding as above for `gitea_actions` and the exact
   destination `https://git.example.invalid/org/repo`. Keep credential values
   out of Git URLs, project settings, the worker and audit records.
3. With the same role and session CSRF, read the current project. Preserve
   unrelated settings when patching `/api/v1/projects/{project_id}`. Example
   `settings.checkout_sync` value for **manual merge**:

   ```json
   {
     "mode": "protected_integration",
     "integration_branch_prefix": "atrium/integration",
     "gitea": {
       "base_url": "https://git.example.invalid",
       "repository": "org/repo",
       "secret_ref": "secret://atrium/example-pr",
       "auto_merge": false
     }
   }
   ```

   The project repository can use HTTPS or a matching SSH URL such as
   `ssh://git@git.example.invalid:2222/org/repo.git`. Both Git targets must
   equal that project URL exactly. Changing `auto_merge` to `true` authorizes
   Gitea's `merge_when_checks_succeed` for the pinned head. Confirm the
   installed forge supports this option and requires the intended CI checks.
4. Inspect `GET /api/v1/ops/updates/checkout-sync`. `awaiting_merge` means
   the server is waiting for the recorded PR. `queued` with `verify_merge`
   requires a capable worker. `succeeded` has the observed base head and
   the verified local/remote SHA pair; deployment requires separate evidence.
   A queued push based on another outstanding local merge waits until its
   predecessor finishes. This wait consumes no delivery attempts.
   The background sweep runs every 15 seconds by default. An owner/admin
   session can also `POST {}` to `/api/v1/ops/updates/checkout-sync/reconcile`
   with CSRF. This acts across eligible projects and may arm pending merges.
5. For `needs_attention`, check the exact repository and PR number, binding,
   latest review, branch tips and ancestry before taking action. Keep failed
   CI visible. Never force a ref, regenerate a PR blindly or change DB status
   to recover. A preview-only selection holds new checkout work and PR polling.
   Archiving also pauses those operations. Neither can cancel an already
   submitted operation at the forge.

Migration 0100 preserves the original rows. New audit events include fingerprints of
the repository, request, progress and result. A pre-0090 completed direct checkout can still be
read using its original evidence. An old queued job with no recorded repository
requires operator review. Atrium cannot infer the original destination from today's
project settings.

An edit in progress can briefly defer a claim, a PR check or a push observation.
Wait for the edit to finish and let the next sweep check the same job. A worker
can retry an explicitly retryable `409 conflict` on a checkout result using the
original lease. This resends the report without repeating the push. For a `409`
on a service report, refresh the plan and repeat the measurement if its build or
revision changed. An altered PR, merge or worker result needs investigation. Preserve
the original job, its audit events and the forge history.

When an alpha destination, active deployment, credential binding or first queue
entry is locked, reconciliation leaves that work for the next sweep. Other
destinations remain eligible. The waiting item retains its place. A lock alone
does not count as a provider request, retry or failure.

An agent token needs `worker:execute` and access to the whole project. Token
rotation, a new team restriction or loss of the project grant during delivery
can leave a job out of the worker's view. Inspect it using an authorized Ops
session. The server limits a new lease to the token lifetime. If the reporting
token or lease expires while the forge is responding, inspect the remote state:
the last request can have reached Gitea even when the local audit rolled back.

For a worker with no new checkouts, inspect its last heartbeat, desired state
and pending update in Ops. `Active leases` includes Git operations even with
zero command slots in use. Scheduling an update stops new work on that worker.
The signed job stays pending until existing commands and Git operations finish
or their leases expire. Check the update grant and the failure report if the
worker remains unavailable. Verify the running build separately after restart.

If a worker goes offline after a push, first check both the integration ref
and the matching PR. A lost result leaves the remote state unknown. At the
lease deadline (default 120 seconds), the server sweep can reschedule the
job with a 30-second backoff. The next worker verifies the existing ref
before any further write. An infrastructure failure on the third checkout
attempt ends automatic retries by default. A merged PR still needs a verification
lease. Task attempts are separate. A pending delivery also prevents deleting the task
or its project. Wait for leases to end before changing the destination,
policy or archive status.

If recovery reports `sync_target_changed`, compare the original request,
worker claim, retry time and reported result with the audit. An invalidated
lease cannot be reused. Preserve the local and remote refs for an operator
decision even when the previous worker eventually reports success.

**Maintenance:** use the [deploy drain](backup-restore.md#4-deploy-drain-restart-and-backup-window-sequence)
for a server-wide change. Use a project drain to hold only that project's new
Git work, PR checks, automatic alpha deliveries, status checks and push observations.
An authorized worker or observer may finish an existing lease. Completed checkouts
retain their place in the pending queue. After resuming, verify the next commit
against the recorded order. A drain does not cancel requests already sent to a
forge, stop an external rollout or disable manual administrative actions.

**Stopping publication:** stop admitting work, wait for current leases, revoke
the integration credential and worker write access, and explicitly disarm any
native merge already scheduled in Gitea. Inspect outstanding PRs and retain
their audit history. Revoking the server binding prevents further authorized
PR operations. Removing `checkout_sync` would restore direct mode for future
work. Keep forge protections enabled. Setting
`ATRIUM_CHECKOUT_SYNC_RECONCILE_INTERVAL_MS=0` disables the periodic sweep
globally; claim/result processing and explicit reconciliation are separate.

## Observe a push to alpha

Use this when an existing push to `dev` already builds, publishes and rolls
out the image. Atrium reads the existing workflow and evidence. It never
dispatches, reruns, cancels or rolls back that pipeline. Manual beta and
approval-only production keep their existing controls.

### Owner setup

1. Obtain approval for the specific project. Complete the [protected checkout](#protected-gitea-checkout)
   checks and install migration 0092. Keep the environment disabled until the
   owner has verified the sources. Finish any active and deferred deployments
   before switching an existing lane. Historical checkout jobs are left alone.
2. Verify the forge supports a branch GET, filtered workflow runs, attempt
   numbers, run jobs and job logs. Use the same `base_url` and `owner/repo`
   as the protected checkout. Give the observer a separate read-only credential
   for that repository's branch, Actions runs, jobs and logs. It needs no Git
   write, PR merge, dispatch, registry write or container access. Keep the PR
   credential and the worker's Git permissions separate.
3. Configure an owner-controlled evidence source with read access to verified
   publication metadata and the active workload's manifest digest. Bind it
   to this project, environment and serving target. Use independent deployment
   telemetry. Do not mount a Docker socket, trust a mutable tag, infer a
   manifest digest from a container ID or accept a caller's claim about the
   running image. An absent issuer or missing digest blocks confirmation.
4. Provision the Gitea token on the server and a separate high-entropy signing
   secret (at least 32 bytes) on the issuer and server only. Use different
   references and values. With a global owner session and CSRF, send each
   of these example objects as a separate `POST` to
   `/api/v1/projects/{project_id}/environment-secret-bindings`:

   ```json
   {"provider":"gitea_actions","secret_ref":"secret://atrium/example-read","destination":"https://git.example.invalid/org/repo"}
   ```
   ```json
   {"provider":"push_evidence","secret_ref":"secret://atrium/example-evidence","destination":"https://evidence.example.invalid/alpha"}
   ```

5. In **Hub → Environments**, add or edit an **Alpha** environment, select
   **Gitea Actions → Watch existing push workflow** and enter the values
   below. The equivalent `POST /api/v1/projects/{project_id}/environments`
   request uses only non-secret references:

   ```json
   {
     "name": "Alpha", "slug": "alpha", "kind": "alpha", "status": "disabled",
     "deploy_policy": "auto", "protected": false, "target_branch": "dev",
     "url": "https://alpha.example.invalid",
     "provider_config": {
       "provider": "gitea_actions", "base_url": "https://git.example.invalid",
       "repository": "org/repo", "workflow": "ci.yml", "ref": "dev",
       "image_repository": "registry.example.invalid/org/app",
       "secret_ref": "secret://atrium/example-read",
       "observe_push": {
         "publish_job": "Publish image",
         "evidence_url": "https://evidence.example.invalid/alpha",
         "readiness_url": "https://alpha.example.invalid/health/ready",
         "secret_ref": "secret://atrium/example-evidence"
       }
     }
   }
   ```

   Use the workflow **file name**, the exact unique publish job display name
   and a registry/repository without a tag or digest. For a PATCH supply
   `expected_revision` from a fresh GET and clear any `target_tag` with
   `null`. Use canonical HTTPS URLs with no credentials, query, fragment or
   redirects. HTTP is for numeric loopback fixtures only. Readiness must be
   below the environment URL on the same origin. The environment's
   `protected: false` is independent of branch protection on `dev`.
6. Map the returned environment UUID in the issuer. Verify the workflow,
   access, serving target and health response with the owner. Only after
   approval, enable via the editor or PATCH the environment with
   `{"status":"active","expected_revision":1}` using its **actual** revision.
   The next verified checkout creates an observation. Verify its full SHA,
   run and attempt, publish job, two matching readings and `push_confirmed`
   timeline entry. Check the task and any separate service acceptance.

### Evidence protocol

On each reading the server sends a GET with `X-Atrium-Challenge` (32 fresh
random bytes as unpadded base64url), `X-Atrium-Environment` (UUID),
`X-Atrium-Commit` (full remote SHA) and `Cache-Control: no-store`. Validate
the requested identity against the issuer's own mapping and measurements.
Never echo an unverified claim into signed data. The issuer receives no Gitea
credential or signing key over HTTP. Respond with HTTP 200 and a JSON object:

```json
{"payload":"<exact serialized JSON string>","signature":"sha256=<lowercase hex>"}
```

Sign the UTF-8 bytes of `atrium.push.v1`, one LF byte and the exact `payload`
string with HMAC-SHA256. No trailing newline or reserialization. The payload
is at most 16 KiB, with exactly these fields (illustrative values):

```json
{
  "version": 1, "challenge": "<request challenge>",
  "project_id": "00000000-0000-4000-8000-000000000001",
  "environment_id": "00000000-0000-4000-8000-000000000002",
  "base_url": "https://git.example.invalid", "repository": "org/repo",
  "workflow": "ci.yml", "branch": "dev",
  "commit": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
  "run_id": 101, "run_attempt": 2, "publish_job_id": 501,
  "image_repository": "registry.example.invalid/org/app",
  "readiness_url": "https://alpha.example.invalid/health/ready",
  "published_digest": "sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
  "running_digest": "sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
  "observed_at_ms": 1800000000000
}
```

Use the Actions API `id` for `run_id`, the exact attempt and the actual
publish job ID. Report comparable OCI manifest digests, including the same
platform when using a multi-platform index. Use Unix milliseconds for the
actual measurement, at most 120 seconds old and at most 5 seconds ahead.
Keep clocks synchronized. If the running digest is different, report it.
If a fact is missing, decline the reading. Never reuse a signed response.

Atrium queries readiness independently, without a token, between two fresh
readings. Return HTTP 200 and JSON such as `{"status":"Healthy","ready":true}`.
`status` must be `ok` or `healthy` (case-insensitive). If supplied, `ready`
must be true, `database` and `storage` must be healthy, and `checks`,
`entries` or `components` must be nonempty maps of healthy statuses or
nested status objects. A redirect, blank response or failing component blocks
confirmation. Both readings must name the same published and running digest.

### Diagnose or stop

- **Push checks:** inspect `dev`, the merged SHA and the exact workflow.
  PR checks and shortened SHAs are insufficient. An older response cannot
  replace a newer attempt. Enumeration is bounded at 10 pages of 50 results.
- **Image publication:** open the attempt link in Hub. Check the job name
  and conclusion. For `NETSDK1152`, resolve duplicate publish paths in the
  project. Atrium stores a reason code and discards provider log text.
- **Running image / Service readiness:** compare the published and active
  digests and check the issuer's mapping, signature, clock and health target.
  Keep the last confirmed deployment visible while the next build is pending.
- **Access denied:** verify the original checkout grant, the separate read
  grant, owner role and evidence grant. Restore access explicitly. A replaced
  binding invalidates an in-flight poll. Missing independent review requires
  review of the affected revisions.
- **Service unavailable:** the default sweep interval is 15 s. Each poll
  has 12 s for HTTP and a 20 s reclaimable lease. After three consecutive
  outages, retry delays grow from 30 s to 5 min. Each sweep selects up to
  32 environments and reads at most four concurrently. Keep
  `ATRIUM_ENVIRONMENT_RECONCILE_INTERVAL_MS` nonzero to enable the sweep.
  A preview-only project selection suspends observation.
- **Stop:** disable the environment as owner, even if a key was revoked.
  Revoking an evidence binding blocks subsequent reads. Existing CI and
  rollout systems continue independently. To leave watch mode, explicitly
  choose a deployment policy. The editor defaults to manual. Check for
  duplicate automation before deliberately selecting automatic dispatch.

## Alpha automatic deployment (ORCHID-like Gitea Actions + Watchtower)

The following dispatch path applies to direct synchronization and environments
without `observe_push`.

1. A reviewed merge completes on the default branch (for example `dev`) and creates a durable
   checkout-sync job.
2. Once the worker reports the exact reviewed merge commit pushed (`remote_head == merge_commit`)
   to the job's target branch ref, checkout sync marks the job succeeded and, in the same
   transaction, queues eligible work for each active, unprotected `alpha` environment
   with policy `auto`. The server starts delivery after that transaction commits.
   The same rule applies when an operator reactivates an environment or when the
   previous deployment finishes. A server restart between commit and delivery
   leaves the work available to the reconciliation sweep.
   - only exact commit source, reviewed merge, confirmed sync of the branch equal to both the
     project's current non-protected default branch and the environment's configured
     `target_branch` (or no explicit target branch), and exact `remote_ref ==
     refs/heads/<synchronized branch>` qualify; a sync of any other branch is persisted as
     succeeded but triggers no alpha deployment and no pending row;
   - a Gitea Actions provider `ref` override must equal the synchronized branch (or
     `refs/heads/<branch>`); a provider config pinned to another ref never dispatches an alpha
     deployment for the synced branch (pending rows are discarded with audit reason
     `provider_ref_mismatch`), so the CI workflow always builds the commit actually synchronized;
   - the task must be Done or awaiting goal acceptance on this exact build. Its run
     must have succeeded with `verify_exit_code = 0`, the matching `merge_commit` and
     a latest review decision of `approve`. The server records the checkout job and
     review decision IDs plus the original snapshot and destination fingerprints.
     The audit action is `environment.alpha_auto_deploy_queued` for an idle destination
     or `environment.alpha_auto_deploy_deferred` when earlier work is waiting;
    - archiving the project, selecting an isolated preview, disabling the environment or enabling protection suspends
     pending delivery. A busy proof holds its position: a later checkout cannot pass it.
     Before dispatch the server rechecks the current repository, direct mode, destination,
     checkout result and completion audit, exact task, verified run and review. A stale
     item is discarded with `environment.alpha_auto_deploy_discarded`. Inspect `reason`:
     `branch_mismatch`, `provider_ref_mismatch`, `checkout_evidence_mismatch` or
     `review_evidence_missing`. Later eligible items can then proceed;
   - provider success requires the original checkout and review evidence. If it has
     changed, the deployment fails with `deployment_evidence_mismatch` and the current
     pointer stays unchanged. Losing the evidence later removes the live indication
     and blocks acceptance and rollback to that build. The timeline retains the history;
   - each unique `(environment, commit)` has a deterministic idempotency key, so retries/replays
     never dispatch twice; overlapping concurrent checkout-sync completions serialize on the
     environment row and still create/dispatch exactly one alpha deployment. Before any provider
     call the server commits a durable `environment_dispatch_claims` row through an autonomous
     connection; if the surrounding transaction later rolls back or fails to commit, a replay
     observes the claim and records `provider_dispatch_outcome_unknown` (`failed`) without
     triggering the provider again (a fresh explicit idempotency key is required to retry).
     Each environment's queue entry is isolated by a savepoint. Each destination
     processes its queue in a separate transaction: if one alpha
     environment fails (for example a durable `environment_dispatch_claims` idempotency conflict
     on its deterministic `(environment, commit)` key after earlier environments already
     dispatched), earlier environments' persisted deployments, provider handles and audit rows
     stay committed. The failing environment remains visible as
     a durable failed deployment (`provider_dispatch_idempotency_conflict`, provider status
     `idempotency_conflict`) with timeline/status event and an
     `environment.alpha_auto_deploy_failed` audit row, and replaying the same checkout sync or
     merge completion returns the stored result without triggering the provider again. An
     existing conflicting deployment row is never overwritten; the failed encounter is still
     audited. A recoverable SQL error inside one environment's savepoint is handled the same way
     (recorded as a `failed` deployment with `database_error` audit metadata) and never rolls back
     earlier environments' deployments, provider handles, timeline or the succeeded checkout sync.
     Deferred pending commits drained after a terminal refresh/re-enable are isolated per commit:
     a conflicting deferred claim or recoverable SQL failure records the failed commit as a
     failed deployment/timeline event plus an
     `environment.alpha_auto_deploy_failed` audit row (`deferred: true`), while the confirmed
     live deployment state, provider handle, timeline/audit and subsequent pending commits
     continue to progress; replaying the terminal refresh or sync completion never duplicates
     dispatch.
3. The provider dispatch produces an image tag derived from the exact commit
   (`<image_repository>:<first12 of sha>`) and a `workflow_dispatch` payload with commit, version
   tag, image tag, environment slug and, for candidate-scoped lanes (beta candidates, production
   approvals and their rollbacks), the immutable approved `artifact_digest`, `tree_sha` and
   `source_commits` from the frozen manifest. Generic webhook dispatch bodies carry the same
   immutable artifact binding. Operational adapters reject beta candidate, production and rollback
   requests without server-verified candidate facts or without a valid immutable artifact digest
   (`candidate_verification_missing` / `candidate_identity_missing`) before resolving secrets or
   touching the transport, so outbound deployment payloads are bound to the exact approved
   artifact and never leak secrets. Gitea Actions requests are HMAC-SHA256 signed
   (`X-Atrium-Signature: sha256=...`) and carry the runtime token only in the outbound header,
   never in persisted handles. The persisted handle records the provider, deployment id,
   environment id, exact commit/tag, image tag, provider `run_id` and `dispatched: true`; the
   append-only `provider_dispatched` timeline event freezes the full immutable dispatch identity
   (`dispatch_identity.version = 1`: provider, deployment id, environment id, exact commit/tag,
   image tag, `dispatch_run_id`/`run_id` and the complete immutable handle snapshot including
   destination URLs/repository/workflow/ref). Later config changes or mutable handle edits cannot
   replace what was actually dispatched, and any handle destination rewrite fails closed with
   `dispatch_handle_mismatch` before any authenticated poll/cancel call.
4. Polling (`POST .../deployments/{id}/refresh`) and cancellation
   (`POST .../deployments/{id}/cancel`) on a production environment require a human manager/owner
   session with approve rights; member sessions, deploy-only PATs and approve-scoped PATs are
   denied before any provider call with unchanged deployment state. Polling applies the
   provider/CI report. A deployment only
   transitions to `succeeded` when the report confirms the exact commit sha and (when supplied)
   version/tag and image tag AND the persisted provider handle belongs to that exact dispatch AND
   the status report echoes the run id and exact image tag recorded in the append-only
   `provider_dispatched` dispatch identity (validated even if the environment provider config
   later removes/changes `image_repository`).
   Provider dispatch responses must include a run identifier (otherwise dispatch fails closed with
   `missing_run_correlation`); polling requires that identifier and the exact commit in the status
   payload. For Gitea Actions the poll follows the dispatched `run_id` through the run-specific
   endpoint (`/api/v1/repos/{repository}/actions/runs/{run_id}`, also used for candidate
   composition polling) rather than a bounded latest-runs list window, so a run pushed out of the
   newest page still confirms; it never accepts an older run or a same-run/different-commit payload
   from a run list; status success also requires the dispatched `image_tag` when an image
   repository is configured. Mismatches become `failed` with a
   redacted error (`commit_confirmation_mismatch`, `tag_confirmation_mismatch`,
   `image_tag_mismatch`, `missing_image_tag_confirmation`, `missing_commit_confirmation`,
   `dispatch_handle_mismatch`, `dispatch_handle_image_mismatch`, `dispatch_run_mismatch`,
   `dispatch_identity_missing`, `run_confirmation_mismatch`, `missing_run_correlation`, ...).
   Missing/corrupt recorded run id or dispatch identity version in the append-only event always
   fails closed (`dispatch_identity_missing`) rather than being treated as "no binding error".
5. If a provider was triggered but persisting its dispatch result fails, the transaction rolls
   back to a savepoint and records the durable deployment as `failed` with
   `provider_dispatch_persistence_failed` (visible event/audit/error). Replaying the same
   `Idempotency-Key` returns that existing failed deployment without triggering the provider
   again; a new idempotency key can start a fresh deployment after the persistence issue is fixed.
6. **Automatic reconciliation (unattended progression).** The server runs a background
   reconciliation sweep (configured by `ATRIUM_ENVIRONMENT_RECONCILE_INTERVAL_MS`, default
   15000 ms, `0` disables it; `environments::reconcile_once` is the one-shot sweep equivalent)
   that polls every active dispatched deployment (`building`/`deploying`) and automatically drains
   `environment_pending_alpha_deployments` FIFO once an automatic alpha environment is idle. Alpha
   rollouts therefore progress to `succeeded`/`failed`/`cancelled` and deferred commits dispatch
   without a user pressing **Refresh status**; production/beta still only initiate from their
   explicit manual/approval flows.
   - **Bounded timeline window.** The deployment timeline endpoint
     (`GET /api/v1/projects/{project}/environments/{environment}/events`) returns at most the
     newest 500 events, ordered oldest-first by append-only event id. Older events beyond the
     window no longer pin the response to stale history, so recent reconciliation, outage and
     confirmation events remain visible after more than 500 entries.
   - **Transient status-observation failures** (provider transport/network unavailable, timeout
     `408`, rate limit `429`, or `5xx` HTTP status) are observations, not confirmed terminal
     provider outcomes. The deployment stays active in its current status with no `failed`
     transition, no `finished_at`, no current-pointer change, and its deferred alpha commits stay
     queued. The outage is recorded as an append-only `status_observation_failed` deployment
     timeline event (`transient: true`, `error_code`) and an
     `environment.deployment_status_observation_failed` audit row; consecutive identical outages
     are deduplicated. Both operational provider adapters enforce the same classification for a
     non-2xx poll response status (for example an injected transport returning HTTP 503) before
     parsing the body, so it is never mistaken for a pending/failed terminal outcome. A later
     successful sweep/refresh applies the real provider result. Manual
     `POST .../refresh` during an outage returns the unchanged active deployment (HTTP 200)
     instead of falsely failing it. The desktop deployment timeline is ordered oldest-first by
     append-only event id and renders `status_observation_failed` as a localized temporary
     retrying notice with its safe `error_code`, never as a failed deployment status; timeline
     or beta-candidate load failures show localized error states with **Retry** instead of empty
     states.
   - Confirmed provider/CI terminal outcomes (`success`, `failure`, `timed_out`, `cancelled`, ...)
     and fail-closed identity/config/tamper errors still transition the deployment exactly as
     before; only transient observation failures are preserved for retry.
7. Provider-returned run URLs are sanitized before persistence/API/event emission: only bounded
   `http(s)` URLs without embedded credentials, fragments, control characters, backslashes or
   secret-like decoded query/path components (token/secret/password/credential/signature/auth/
   session/JWT/AWS access-key/JWT-like values, embedded-credential URLs inside query values,
   sensitive path segments such as `token/...`, percent-encoded or case variants) are stored; the
   parser-normalized URL is persisted rather than the raw provider string. Unsafe URLs are dropped
   and never echoed, including configured webhook/Gitea fallback URLs, persisted-handle fallbacks
   and the desktop link rendering (unsafe URLs render as inert text, never as anchors).
8. Queued production deployments are pre-dispatch and are never polled: every `queued` deployment
   returns `409 conflict` on refresh regardless of mutable snapshot flags/thresholds, and durable
   `environment_production_approvals` rows are checked against the effective approval threshold
   (maximum of the frozen snapshot threshold, append-only `approval_recorded` event evidence, and
   the live environment threshold while no `provider_dispatched` event exists). A tampered
   status/flag, lowered or stripped snapshot threshold, or reclassified environment below
   threshold still returns `409 conflict` without dispatch/state advance. Cancelling such a queued
   request does not call the provider. The desktop timeline hides **Refresh status** for any
   queued deployment, any `snapshot.approval_pending` deployment, or a snapshot whose frozen
   threshold still exceeds collected approvals (regardless of environment kind) and shows
   **Awaiting approval** while keeping cancel available.
9. Environment configuration changes (including `required_approvals` or provider config) bump the
   environment revision and invalidate any pending multi-approval production request: a further
   approval targeting the stale snapshot returns `409 conflict` without dispatch or new approval
   rows. Cancel the stale request and start a fresh approval under the new configuration.

### If alpha is not updated

1. Inspect the task detail **Deployment status** section and the environment timeline.
2. If checkout sync failed with `needs_attention` (for example `embedded_credentials` for a
   malformed URL or `remote_diverged`), the task is explicitly shown as not deployed and the
   `checkout.sync_failed` event carries `status: needs_attention`. Fix the remote URL/branch and
   re-run sync; do not force-push `main`/`master`.
   - SSH remotes with a login username and port (`ssh://git@host:2222/org/repo.git`) are valid.
   - Passwords/tokens in URLs (`ssh://user:secret@...`, `https://token@...`) are rejected as
     `embedded_credentials`.
3. If the deployment is `failed`, inspect the redacted error and provider run URL, correct the
   provider config/workflow, then trigger a new deployment (or refresh).
4. `pending`/`building` deployments can be cancelled, but cancellation is terminal only after
   the provider/CI confirms it: pending/queued/acknowledged-only responses return `409 conflict`
   and negative/error responses, contradictory status fields (for example `cancelled: true` with
   `status: running`, or `status: cancelled` with `cancelled: false`) and mismatched provider
   identity echoes (wrong run id, commit, version/tag, image tag, deployment or environment id)
   fail closed (`503 dependency_unavailable`) while the deployment remains active and retained
   pending alpha commits stay undispatched. Only an unambiguous confirmed cancellation
   transitions the deployment to `cancelled` and drains pending alpha commits FIFO. Terminal
   deployments cannot be cancelled.

## Beta candidate promotion

1. In the **Beta candidate picker** select one or more `done` tasks that have exact merge commits.
   The picker loads all Done pages and checks the project, count, task IDs and revisions. If a
   page is missing, duplicated or stale, refresh the list before choosing a build.
2. Confirm tests passed and enter a test evidence summary; resolve any conflicts. These client
   hints are kept for compatibility only — the server still requires the provider/CI composition
   report over the actual selected tree before freezing. A change to a selected task, the target
   beta or your permissions clears the confirmation. Review the selection and confirm again.
   The name and test notes stay in the form while you work in the same project.
3. **Freeze candidate** validates selected task evidence/prerequisites and then invokes the beta
   environment's provider/CI composition step for the exact selected task base/head source commits
   on the earliest selected task base commit. The provider/CI must merge/build/test that actual
   composed tree and return the exact composed commit SHA, tree SHA, immutable `sha256:` artifact
   digest, exact included source commits, an explicit `tests_passed: true` test confirmation, a
   non-empty test summary and no conflicts. Pending/queued/running envelopes are not final reports
   (async adapters keep polling; webhook adapters fail closed), and every outer and nested
   `composition` report level is validated fail-closed: failure/error/conflict/test evidence at
   any level overrides success-looking evidence at another level, and scalar identity fields
   (head/tree/artifact/base/digest/source commits/verified ancestors) must agree across levels
   (disagreement or a non-object nested report fails as `composition_evidence_mismatch` /
   `composition_report_invalid`). A final success report without explicit test confirmation fails
   closed as missing tests. Persisted candidate manifests are likewise checked so outer manifest
   fields and nested `verification` fields (including source commits) must agree before beta
   promotion, production approval or rollback dispatch. Provider summaries are secret-redacted and bounded
   before they enter the immutable manifest, API response, events or snapshots. Server-side
   validation rejects conflicts (`409 conflict`), failed tests (`409 conflict`), failed builds,
   source-commit mismatches or missing identity before any candidate row, audit/event or deployment
   provider dispatch is persisted. On success the frozen manifest stores the canonical SHA-256
   digest, composition identity fields, `verification.authority = "server"`,
   `verification.composition_verified = true`, per-task run/review evidence refs and idempotent
   replay keyed by the deterministic composition request digest. Server-authoritative verification
   still requires each selected task's latest merged run to be `succeeded` with
   `verify_exit_code = 0` and its latest review decision to be `approve`. Selection prerequisites
   are resolved from persisted run base commits: every merged task whose merge/head commit is the
   base of a selected task (transitively) must also be selected, while independent later tasks
   whose base builds on no unselected predecessor may be selected alone. Unknown/legacy bases or
   missing base/head composition evidence fail closed.
   - The desktop sends `expected_task_revisions` in the same order as `task_ids` and
     `expected_revision` for the chosen beta. For clients without revisions the server records
     the initial state. The provider runs between two short transactions. Changes to the
     selection, source, destination, credentials or grants during the build prevent the freeze.
   - Each new freeze records the original revisions and fingerprints of the manifest and
     destination. Historical manifests keep their original receipts. A changed workflow,
     missing task link or superseded approval can leave a candidate visible only in history.
     To build against a changed workflow, review the new target and use a new candidate name.
   - If a response is incomplete or its outcome is uncertain, use **Refresh status**.
     Wait for the environment, candidate and Done lists to reload. Check the resulting
     deployment and avoid submitting a second build while the first outcome is unknown.
4. **Promote to beta** re-validates the frozen candidate against current persisted evidence,
   selection prerequisites and persisted composition columns/manifest identity before creating a
   beta deployment from the **composed commit SHA** (a review rejection or tampered composition
   identity recorded after freezing blocks promotion); rejected selections persist no deployment
   and make zero provider requests. Candidate provider requests also fail closed unless the
   verified candidate and its prerequisites match the exact composed commit, tree SHA, artifact
   digest and source commits. The beta environment must be active and have no other active
   deployment. Repeating a promotion request (same candidate and version tag) while its deployment
   is active or after success/current-revision changes returns that durable deployment with
   `x-atrium-idempotent-replay: true` and never dispatches the provider again. Reusing an explicit
   `Idempotency-Key` for a different candidate or version tag is rejected with
   `409 idempotency_conflict`. Without an explicit key, retrying the same promotion after a failed
   or cancelled attempt creates exactly one fresh deployment (`...:fresh:<uuid>`) and repeated
   requests while that retry is active replay the retry; explicit-key retries keep strict replay
   semantics. Confirm provider success via refresh; the beta environment's **current** succeeded
   deployment is the latest stable beta snapshot and production target (superseded succeeded beta
   deployments are ignored). When multiple beta environments have current succeeded snapshots, the
   latest stable beta is ordered by the append-only `status_changed` → `succeeded` timeline event
   identity (authoritative confirmation order), not mutable `finished_at`/`updated_at` timestamps
   or deployment ids. Production approval and rollback copy and verify the same composed
   identity and only attribute selected candidate tasks to the deployed snapshot. In the desktop
   UI a promoted candidate exposes **Retry promotion**, which retries the same immutable candidate
   and relies on the server replay/fresh-retry rules so only a failed/cancelled attempt causes one
   new provider dispatch.

## Production deployment and rollback

1. Open the production environment card; the **Production deployment** panel shows the latest
   stable succeeded beta snapshot, the current production deployment and the previous succeeded
   deployment.
2. Only a manager/global owner/admin authenticated with a human browser session sees
   **Deploy to production**; PATs with `environment:approve` are denied in both UI and API. The
   confirmation dialog requires a non-empty reason and the explicit confirmation checkbox.
3. `required_approvals` (1–10) is enforced with durable distinct human approvals. When it is
   greater than one, the first approval creates a `queued` production deployment without
   dispatching the provider; repeating the same account is rejected (`409 conflict`), and another
   distinct human manager/owner approval is required. The provider is dispatched only when the
   threshold is reached. Each approval is audited as `environment.production_approval_recorded`;
   dispatch authorization is also audited as `environment.production_approved`. If a previous
   approver loses access before dispatch, cancel the pending request and collect new approvals.
   Under the same transaction the server checks the voters, the sequence of approval events
   and their audits. The original request receipt protects the target throughout the vote.
   The Hub shows progress for the open request and disables another vote from an account
   that already voted. If the vote, threshold or source changes while a confirmation is
   open, check the latest target and vote count before continuing. An active deployment
   prevents competing deployments and rollback. A rejected request leaves the reason in
   the dialog. After a lost or uncertain response, use **Refresh** and inspect the saved
   timeline before retrying. Changing tabs does not resolve an uncertain response.
4. The server rejects direct production triggers (`POST .../deployments`), stale/non-latest beta
   snapshots (`409 conflict`), missing confirmation/reason (`422`), non-managers (`403`), and any
   concurrent production deployment for another target. Production eligibility requires the beta
   deployment snapshot to have been requested while the environment was actually `beta`
   (`snapshot.environment_kind = "beta"`): reclassifying a previously deployed `custom` environment
   to `beta` leaves its existing deployment ineligible as a stable beta snapshot. Rollback
   snapshots preserve the target deployment's original `environment_kind` provenance, so rolling
   back on a reclassified environment cannot launder a custom/alpha deployment into a stable beta
   snapshot (legacy rows without recorded provenance stay ineligible, fail-closed).
   A missing confirmation, inactive source or changed proof on the newest beta removes the
   production target. Check the latest beta evidence before continuing. Production never
   selects an older build automatically to compensate for a damaged snapshot.
   - The first approval freezes the exact beta target (`beta_deployment_id`, beta environment,
     commit sha, version/tag) in the deployment snapshot; the confirmation dialog displays and
     submits that frozen snapshot and freezes the destination environment revision
     (`expected_revision`) captured when the dialog opened. If the environment is edited while
     the dialog is open, submission fails with `409 revision_conflict` instead of approving
     under an unconfirmed configuration. Further approvals must match the frozen target and the
     target must still be the latest stable beta; a retargeted/tampered request is rejected
     without dispatch or additional approval rows.
   - Production replay identity is bound to the exact immutable beta deployment id (not only
     commit/version tag), so two distinct beta snapshots sharing a commit and tag do not collide
     or replay each other. Reusing the same explicit `Idempotency-Key` for a different beta
     snapshot fails closed with `409 idempotency_conflict` without a new deployment or dispatch.
     Replaying a request with the same explicit `Idempotency-Key` (including
     a second approver's finalizing approval stored in `environment_production_approvals`) returns
     the same durable deployment with `x-atrium-idempotent-replay: true` before the pending/active/
     stale-target guards and before the destination revision check, without recording duplicate
     approvals or dispatching the provider again. Because a successful deployment bumps the
     environment revision, replaying the original request with the destination revision frozen by
     the confirmation dialog still succeeds after success on both the deployment-row and
     per-approver approval-row replay paths.
     Cancelling a pending production request (or a failed/rolled-back production request) allows
     a fresh approval for the same stable beta snapshot without an explicit `Idempotency-Key`;
     explicit `Idempotency-Key` callers keep strict replay semantics. Implicit-key fresh retries
     share the deterministic base-key retry lineage, so repeated requests during and after a
     successful retry replay that successful retry (also with the original frozen destination
     revision after success) instead of creating another deployment from the original
     failed/cancelled attempt; a failed fresh retry remains retryable. For a multi-approval
     request whose first approver used an explicit key, a later no-key approver replaying their
     approval after success still resolves the same immutable beta deployment instead of creating
     a duplicate; each intended attempt dispatches the provider exactly once and replays never
     move `current_deployment_id`. Rollback deployments copy the target's
     `beta_deployment_id`/production provenance but are never part of the production-approval
     replay identity: implicit replays skip rollbacks (returning the original approval deployment
     or retrying the latest approval attempt), and reusing a rollback's explicit `Idempotency-Key`
     for a production approval returns `409 idempotency_conflict` instead of replaying the
     rollback. A failed explicit-key approval retried without a key becomes a fresh implicit
     attempt, and subsequent no-key repeats replay that attempt rather than the failed explicit
     row.
5. Rollback picks a previous `succeeded` deployment in the same environment: a new deployment
   restores the exact previous commit/tag through the provider, and production rollback requires
   manager/owner approval. Rollback choices and direct rollback targets are bound to the
   environment's currently configured provider destination: editing the provider destination to
   another destination invalidates the previous destination's `current_deployment_id`, hides its
   deployments from `previous_succeeded_deployment`/rollback choices, and rejects a direct rollback
   request to that old deployment with `409 conflict` and zero provider dispatches. Rollback to a
   deployment confirmed for the current matching destination continues to work. The previously
   live deployment stays `succeeded` and remains the environment's `current_deployment_id` while
   the rollback is queued/building/deploying; it only
   becomes `rolled_back` and is superseded after the provider/CI confirms the exact restored
   commit. A failed, cancelled or refused rollback therefore never takes the live environment down.
   The rollback snapshot copies the target deployment's manifest/beta provenance and original
   `environment_kind`, never replacing it with the environment's current kind.
   Rollback cannot target the current deployment, a non-succeeded deployment, another
   environment, an old destination's deployment, or run while another deployment is active.
   Replaying a rollback with the same
   explicit `Idempotency-Key` returns the existing deployment without clearing
   `current_deployment_id` or re-marking the now-current rollback deployment as `rolled_back`.
   Replay is resolved before the frozen destination `expected_revision`/status/destination checks,
   so retrying the original rollback confirmation with its pre-success revision still returns the
   durable rollback after success bumped the environment revision and moved
   `current_deployment_id` (the implicit replay key walks one `superseded_deployment_id` step
   back to recover the original confirmation identity). Without an explicit key, a failed or
   cancelled rollback attempt is retryable for the same target with a fresh idempotency key (the
   failed/cancelled row remains in history); repeated implicit requests during and after that
   successful retry replay the latest retry attempt instead of creating another deployment, and
   destination-binding conflicts still reject brand-new rollbacks after a provider destination
   edit.
6. The environment list distinguishes the confirmed **Live version** (`current_deployment`) from
   the newest **Last deployment** (`last_deployment`), so a newer failed/cancelled attempt is shown
   separately from the still-live version.
7. Task deployment visibility follows the current snapshot, including beta candidates and
   production rollouts/rollbacks linked through its candidate/manifest, `beta_deployment_id` and
   `rollback_of_deployment_id` lineage. When a newer deployment supersedes a task's deployment the
   task is no longer reported as deployed on that environment; rolled-back tasks show their
   terminal `rolled_back` state with `deployed: false`. Task attribution is bound to persisted
   merge evidence and verified commit ancestry: a task is reported deployed when its persisted
   merge commit is the confirmed deployment commit or a verified ancestor of it using persisted
   run `base_commit`/`head_commit`/`merge_commit` edges, checkout sync auto-deployments only
   attribute tasks whose latest merged run passed verification/review, and candidate task entries
   must match a persisted merge commit plus the provider-verified ancestor list persisted in the
   frozen manifest (tampering that evidence fails closed to not deployed).
   Environment deployment SSE events carry `task_id`/`task_ids`, and desktop task summaries
   reconcile from those server payloads (including rollback/candidate events). Desktop board task
   cards also render the honest deployment state (`Deployed` with environment names, `Not
   deployed`, or warning-styled `Not deployed` plus checkout-sync needs-attention) from the same
   task deployment summary query, so a done card never implies deployment without server evidence.

## Schema migrations

AT-S16 environment migrations are additive. Published migrations through
`0056_project_loop_configuration_pause.sql` keep their versions and checksums; environment
management adds `0057_environments.sql` through
`0066_environment_production_approval_replay.sql` (adds nullable
`environment_production_approvals.idempotency_key` with a per-environment/approver unique replay
index). Running the embedded SQLx
migrator upgrades a `dev` database at `0056` in place without rewriting applied dev checksums;
`crates/atrium-server/tests/at_s16_environments_migration.rs` covers both fresh installation and
upgrade from `dev` against real PostgreSQL, and re-running on an up-to-date database is a no-op.

## Provider result verification

`deployment_evidence_mismatch` means that the provider reported success but the server could
no longer verify the recorded selection, approval, source deployment or rollback target.
The environment keeps its previous pointer. Compare the deployment timeline, review and
provider history before intervening: the external side effect may already have occurred.
Preserve the audit and dispatch claim. Resolve a discrepancy with a newly approved deployment
or rollback. A temporarily busy evidence row can instead be retried after the writer finishes.

Terminal provider/CI conclusions are never left `building`: `cancelled`/`canceled` becomes
`cancelled`; `failure`, `timed_out`, `startup_failure`, `skipped`, `neutral`, `action_required`
and `stale` become `failed` (including candidate composition reports), and a `completed` run
without a success conclusion fails closed with `provider_conclusion_not_success`. This releases
the environment's active deployment slot so a subsequent deployment can be dispatched.

Version/tag labels on trigger and beta-promotion requests must be safe git tag refs of at most
256 characters (`422 validation_failed` at `/version_tag` otherwise). Implicit beta promotion
idempotency keys are fixed-length hashed identities (`cand:v1:<sha256>`) so every accepted tag
length, including a `:fresh:<uuid>` retry after a failed/cancelled attempt, fits the persisted
key bound.

The server NEVER marks a deployment succeeded from a request alone. Only the provider adapter's
status report applied by `refresh_deployment` (or an equivalent server-side status sync) can
transition `deploying → succeeded`, and only after matching the persisted exact commit sha and
version/tag/image tag against the immutable dispatch identity stored in the append-only
`provider_dispatched` event and the provider handle (provider, deployment, environment,
commit/tag, image tag, run id and `dispatched` flag all must match; changes to current provider
config cannot weaken the check). Similarly, cancellation is only terminal after the provider/CI
confirms it: Gitea Actions and generic webhook cancel responses are parsed fail-closed —
explicit `cancelled: true`/`cancelled|canceled` status/conclusion or an empty 2xx/204
acknowledgement confirms cancellation, while pending/queued/running responses return a pending
report (service returns `409 conflict`), and negative responses (`cancelled: false`, `error`,
failed/rejected statuses) return `provider_cancel_rejected` (service fails closed). Contradictory
status fields (e.g. `cancelled: true` with `status: running`, or `status: cancelled` with
`cancelled: false` or a failed conclusion) also fail closed, and any provider response echoing a
mismatched run/deployment/commit/version/image identity is rejected as
`provider_cancel_identity_mismatch` before the adapter accepts it. The service independently
verifies the cancellation report's run id, exact commit, version tag and image tag against the
immutable dispatch handle. Pending, contradictory or negative cancellation never marks a
deployment terminal and never drains/dispatches retained pending alpha commits; only a confirmed
report transitions to `cancelled` (with matching commit) and drains the pending alpha queue.
Provider-returned URLs are sanitized; credential-bearing,
fragment, control-character, backslash or secret-query/secret-value URLs are discarded.
Candidate-sourced provider requests additionally carry server-verified
candidate facts and are rejected with `candidate_verification_missing`,
`candidate_unverified`, `candidate_selection_noncontiguous` (including omitted merged predecessors)
or `candidate_head_mismatch` / `candidate_identity_missing` before any dispatch, poll, cancel or
rollback. Beta/production deployment snapshot identity (`candidate_identity`, `artifact_digest`,
`composition_tree_sha`) must match the frozen candidate columns and manifest; tampering the
composed commit/tree/artifact fails closed before promotion, production approval or dispatch.
Provider/CI success confirmation fails closed on contradictory evidence: any status/conclusion,
boolean (`success`/`failed`/`cancelled`) or non-empty `error` field that contradicts a success
claim, or malformed status evidence, produces a terminal failed deployment
(`contradictory_provider_evidence`) and can never move `current_deployment_id`. A success report
carrying a non-empty `error` is likewise rejected by the service confirmation gate.
Provider/CI success confirmation for beta candidates, production approvals and rollbacks of either
also requires the provider status to echo the exact immutable `artifact_digest`; a missing digest
fails as `missing_artifact_digest_confirmation` and a different digest fails as
`artifact_digest_mismatch`. Both operational adapters (Gitea Actions and generic webhook) enforce
this before returning success, and the service independently re-checks the persisted deployment
snapshot (`candidate_identity`/manifest/`artifact_digest`) before any `succeeded` transition, so a
missing, tampered or unconfirmed artifact can never become the live deployment for beta,
production or rollback. All supplied identity aliases are validated consistently: commit aliases
(`head_sha`/`commit_sha`/`head_commit`/`sha`), tags (`version_tag`/`tag`), artifact digests
(`artifact_digest`/`bundle_digest`) and run ids (`id`/`run_id`/`workflow_run_id`/`runId`) must
agree in every provider status/dispatch payload, and snapshot `artifact_digest`/manifest/nested
`verification`/`candidate_identity` identities must agree; malformed or conflicting aliases fail
closed (`conflicting_identity_aliases`, `conflicting_run_correlation`,
`conflicting_candidate_identity_aliases`) before any success transition. Missing, empty,
malformed or alias-conflicting candidate `artifact_digest`/`bundle_digest` values are likewise
rejected or failed for beta, production and rollback before any dispatch or success transition.
Provider configuration
URL aliases (`base_url`/`gitea_url`, `webhook_url`/`url`, `status_url`, `cancel_url`) are compared
including case variants and must agree before secret resolution/dispatch; the operational HTTP
transport re-validates every outbound URL and header (no embedded credentials, secret-like query
values, fragments, unsafe methods or header injection) and redirects remain disabled, so runtime
secrets never reach an unauthorized destination.
Tests use the explicitly injected fake provider and a Gitea
Actions + Watchtower fixture over a recording transport; no live deployment or network call is
performed by tests or this task.

## Troubleshooting checklist

- `409 revision_conflict`: reload the environment; update with the current `expected_revision` or
  `If-Match: W/"<revision>"`.
- `409 conflict` on deploy: another deployment is queued/building/deploying — refresh, cancel or
  wait for it. Distinct alpha commits confirmed during the active deployment are retained and
  dispatched FIFO after it finishes; the server reconciliation sweep drains them automatically
  after the active deployment is confirmed terminal.
- Deployment stuck `building`/`deploying` during a provider outage: check deployment timeline for
  `status_observation_failed` events (`provider_unavailable` or `http_status_5xx`/`408`/`429`)
  and `environment.deployment_status_observation_failed` audit rows. These are transient
  observation failures; the deployment remains active and will be retried automatically (or on
  manual refresh) without needing to re-trigger. If `ATRIUM_ENVIRONMENT_RECONCILE_INTERVAL_MS=0`
  is set, automatic reconciliation is disabled and refresh must be triggered manually.
- `409 conflict` on cancel: the provider/CI did not confirm cancellation yet (pending/queued/
  acknowledged response); the deployment stays active and retained pending alpha commits stay
  undispatched — retry cancel after the provider reports cancellation, or refresh to apply the
  provider's terminal state. `503 dependency_unavailable` on cancel means the provider rejected
  the cancellation request (negative response), returned contradictory cancellation fields, or
  echoed a mismatched run/commit/tag identity and nothing was terminated; fix the provider state
  and retry.
- `409 conflict` on refresh: the deployment is a queued pre-dispatch approval request still
  awaiting distinct approvers (`status = queued`, `snapshot.approval_pending = true`, or durable
  approval rows below the frozen threshold); refreshing never polls the provider or changes its
  state until the approval threshold is reached (even if the snapshot flag, threshold, status or
  environment kind were changed concurrently).
- `409 conflict` on environment update involving `kind: production`: production kind is
  immutable in both directions (no reclassification into or out of production, with or without
  deployment history); create a dedicated production environment and approve the stable beta
  snapshot explicitly. `409 conflict` on setting `deploy_policy = approval` outside production is
  also expected: approval policy is production-only. A concurrent reclassification while a member
  rollback is in flight is rejected with `403 forbidden` because rollback re-authorizes against
  the locked environment row.
- `409 conflict` on a further production approval: the environment configuration changed after the
  pending request was created (revision mismatch), the frozen beta target no longer matches, or
  the beta snapshot is no longer the latest stable beta. Cancel the stale pending request (no
  provider call) and start a fresh approval under the current configuration/target.
- `422 validation_failed` on a task deployment: the commit sha does not match the task's persisted
  merge commit; use the exact recorded merge commit or remove the task attribution.
- `provider_dispatch_persistence_failed` deployment error: the provider was triggered but Atrium
  could not persist the dispatch handle/status. The deployment is durably `failed` and its
  idempotency key will not dispatch again; investigate database health and trigger a new
  deployment with a new idempotency key if needed.
- `provider_dispatch_outcome_unknown` deployment error: a previous attempt with the same
  idempotency key committed a durable dispatch claim but its transaction/commit failed before the
  provider result was persisted. Atrium fails closed instead of re-triggering the provider;
  verify the provider/CI run state and, if a truly new attempt is intended, submit a new
  idempotency key.
- `missing_run_correlation` provider error: the provider dispatch response did not return a run
  identifier, so the run cannot be safely polled; fix the provider/CI response contract and retry.
- `422 validation_failed` with `status_url`: configure a status URL on every operational
  `generic_webhook` environment (and authorize its secret binding); without it Atrium rejects the
  config/dispatch instead of leaving an unconfirmable deployment pending forever.
- `403 forbidden` / `insufficient_scope`: check project role and PAT scopes
  (`environment:read|deploy|approve|manage`) and that the token is not read-only.
- `422 forbidden_secret`: remove raw credential fields from `provider_config`; use `secret_ref`.
- `422 validation_failed` with `secret_binding_required`: an owner/admin must authorize the exact
  project/provider/secret_ref/destination via `POST .../environment-secret-bindings`; verify the
  Gitea destination is `<base_url>/<repository>` and webhook bindings cover every configured URL.
- `secret_binding_denied` on a deployment refresh/dispatch: the owner-authorized binding was
  revoked, the authorizing account is no longer an active global owner/admin, or the environment
  destination does not match a binding. The server rejects the action before any provider request.
- `checkout_sync_needs_attention: true` on task deployment summary: the task is not presented as
  deployed until checkout sync succeeds for its commit.

- Alpha auto-deploy did not run after a succeeded checkout sync: verify the job's
  `target_branch` equals the project's non-protected default branch and the alpha environment's
  `target_branch`, and that `remote_ref` equals `refs/heads/<branch>` and `remote_head` equals the
  reviewed merge commit. Syncs of non-default branches never trigger alpha. Also verify the job's
  task/run has persisted `done` + succeeded merge run + `verify_exit_code = 0` + latest `approve`
  review decision; missing or rejected review evidence fails closed for both immediate and
  deferred deployment. Inspect `environment.alpha_auto_deploy_discarded` audit rows for pending
  commits dropped after a target-branch change (`branch_mismatch`) or missing/rejected review
  evidence (`review_evidence_missing`). For a failed automatic deployment on one environment
  (for example `provider_dispatch_idempotency_conflict` with an
  `environment.alpha_auto_deploy_failed` audit row), inspect that environment's failed
  deployment/timeline and `environment_dispatch_claims`; other alpha environments dispatched by
  the same succeeded checkout sync remain unaffected. Replaying the same sync does not
  re-trigger the provider; resolve the conflicting claim/deployment before the next reviewed
  commit instead of deleting claims blindly. Failed deferred commits appear with their
  `commit_sha` in the failed deployment/timeline and `environment.alpha_auto_deploy_failed`
  audit (`deferred: true`); later pending commits can still dispatch after an isolated failure.
- Beta candidate selection is rejected as a conflict/gap: the manifest must include every
  dependent prerequisite (transitive merged predecessor) of the selected tasks; selecting only a
  dependent change would silently deploy unselected predecessors. Independent later tasks may be
  selected alone only when their branch base equals the proven project baseline (or a selected
  predecessor's merge/head); an unlinked base fails with `beta candidate composition baseline is
  not a proven persisted commit`, and a composition report with a wrong/missing baseline or
  unverified selected commit ancestry is rejected before any provider deployment dispatch. Legacy
  tasks without recorded `base_commit` fail closed and require every earlier merged task. There
  is no fixed lifetime task-count ceiling.
