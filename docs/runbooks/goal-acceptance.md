# Goal acceptance and reusable rules

## Before enabling the new worker

Apply migrations `0087_goal_acceptance.sql` and `0088_goal_rule_sources.sql` through
the normal server upgrade. Drain older workers before switching the server and worker
together. The planner produces schema 2; an old planner cannot supply the required
review and rule assessment. Already closed tasks keep their history.

Every new top-level implementation needs independent functional evidence to finish,
including directly assigned tasks. Set up an owner-operated verifier first. Without a
matching probe the goal remains blocked after merge. A supervisor can continue
independent work; tasks depending on this goal wait for acceptance.

## Planning and human decisions

The planner records a literal source, initial state, observable result, test and
responsible child indices for each outcome. A separate read-only reviewer sees the
original request, attachments, available roles, existing tasks and proposed plan.
It checks for missing operations, assumed inputs, unsupported duplicates and missed
or overbroad generalizations. Approval permits planning and proposals only.

In **Knowledge → Proposed**, inspect **Rule for future tasks**, the original excerpt,
the applicability condition in the title, the action, the team and the target role.
If the team list is unavailable, the panel shows the team's ID. Project rules
reach all roles in the goal's team. A list of roles creates separate proposals for
those roles in that team. An interactive human with approval rights decides each
one independently. Repeated requests link to the original decision. Source quotes
stay in citations; future prompts receive the approved condition and action.

To check the effective selection use `GET /api/v1/projects/{project_id}/knowledge/active?role_key={role}&team_id={team}`.
The response includes shared guidance and rules for the selected team. Each restricted
document carries its own `team_id`. Omitting the team from the request selects only
shared guidance.

Use **Supersede** to propose a revised action (maximum 1,200 UTF-8 bytes). The
condition, audience and citations stay fixed. The previous active version applies
until approval. Disabling or archiving a rule removes it from future prompts.
Approval, enable and restore check the complete selection for each affected role.
If it exceeds the reserved 16 KiB or 64 documents, shorten or disable a rule first.
The ordinary 8 KiB selection and default project/role guidance remain separate.

## Configure a verifier

1. Use an interactive global owner account to create a writable PAT with the sole
   scope `acceptance:verify`, exactly one project and, optionally, a team allowlist.
   Keep it in a private file accessible only to the verifier account. Keep it out
   of repositories, worker environments, logs and test services. Use a separate
   service account for any upstream data access and limit it to the test tenant.
2. Read the original goal and each check in task detail. Obtain the immutable
   `version`, `key`, `service` and build requirements from
   `GET /api/v1/projects/{project_id}/acceptance`. A session or `task:read` PAT
   can see task text. The verifier receives blocked plans with text fields removed.
3. Implement and review a trusted probe for each check. For external checks link
   the environment slug to an active, unprotected **alpha** or **custom** environment
   with a current successful deployment. For dispatched builds, the exact commit,
   destination and run must still match the immutable dispatch event. For an
   [observed push](environments.md#observe-a-push-to-alpha), the verified Git
   history and `push_confirmed` event must cover the local build and all required
   ancestors. Each report revalidates all deployments in the same plan.
   [Environment setup](environments.md) covers provider configuration.
4. Put the approved mappings in a private operator-controlled JSON file. The
   following example uses illustrative IDs and loopback endpoints. Supply real
   IDs from the queue. Endpoints must use HTTPS or loopback HTTP, with no user
   information, query string, fragment or redirect. The CLI sends no Atrium
   credentials to them. Restrict access to the probe host and isolate test writes.

```json
{
  "project": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9ec1",
  "checks": [
    {
      "version": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9ec2",
      "key": "export",
      "target": "http://127.0.0.1:8085/test/export",
      "expected": {"currency": "CZK", "total": 120}
    },
    {
      "version": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9ec2",
      "key": "import",
      "service": {"environment": "alpha", "operation": "ledger.read", "import": true},
      "target": "http://127.0.0.1:8085/test/persisted",
      "source": "http://127.0.0.1:8085/test/source",
      "test_import": "http://127.0.0.1:8085/test/import"
    }
  ]
}
```

```sh
atrium-cli --server https://atrium.example.org --token-file /private/verifier.pat \
  acceptance verify --config /private/checks.json --watch
```

Omit `--watch` for one pass. Watch reloads the file each minute. It prints counts
of reports and accepted tasks. Monitor process errors, including a revoked PAT
or an invalid mapping file. A successful CLI exit can include zero accepted tasks.
Only the exact version, key and service tuple selects a test. Direct assignments
and manually assembled goals use the `original` check with no `service`: supply
a reviewed comparison covering the full request. Route work needing deployment
and import checks through the planner to record those explicit conditions.

## Probe contract

- Each `target` GET must read the actual build and return HTTP 200 JSON with
  `result: "passed"`, `build_commit` (full SHA), `included_commits` containing
  every required ancestor and, for an external check, `deployment_id`. When the
  check's `deployment_commit` differs from the plan's `build_commit`, measure the
  deployed SHA as `build_commit` and also include the original local build in
  `included_commits`. The CLI sends the plan's ordered requirements followed by
  that local build. Leave the stored plan unchanged. Derive
  identities from the running deployment and verified build provenance. The
  verifier trusts these endpoints; keep them separate from agent-controlled code.
- For a comparison, return `value` matching the configured JSON `expected` exactly.
  For external reads also include `data_at_ms`, the Unix millisecond timestamp
  of the live read during this probe. Synchronize clocks on the participating hosts.
- For imports, return `records` as unique non-empty strings encoding the complete
  canonical identity and relevant persisted values of each record. Include tenant
  and period when relevant. Both the target and the source must use the same format.
  The target must start empty. The `source` GET must return fresh `data_at_ms`,
  `result: "passed"` and a non-empty `records` array. The verifier POSTs to
  `test_import` twice with distinct `Idempotency-Key` values. Each POST must finish
  synchronously with HTTP 204 or HTTP 200 and `result: "passed"`. After each POST
  the target GET must reload and match every source value, without extra rows or
  duplicates. Provide a disposable empty target for each fresh verification;
  the CLI never clears existing data.
- HTTP 401/403 indicates missing authorization. Transport errors and HTTP 408,
  429, 502–504 indicate unavailability. HTTP 500, malformed results, a non-empty
  initial target or incorrect persisted values fail the check. `result: "skipped"`,
  connectivity alone and empty responses to reads cannot pass.
- The verifier submits only identifiers, measured status, counts, timestamps
  and a SHA-256 digest of the redacted observation to
  `POST /api/v1/tasks/{id}/acceptance`. Keep raw records and credentials local.
  Each write must use the latest task revision. An observation must be from the
  current request, at most 15 minutes old and tied to the exact build. Earlier
  passes must still be valid when the final check arrives. Revocation, expiry,
  a different deployment or a new request invalidates earlier evidence.

## Recovery

Open **Environments → Connected services** or the affected task for the operation,
last check, last success, data time and deployment state. Restore connectivity,
authorization or fresh data and allow the watcher to repeat that check. Other
fresh passes are reused. The verifier consumes no coding attempts. For a failed
assertion or a skipped check, investigate the implementation or test configuration
before choosing **Check again** (`POST /api/v1/tasks/{id}/acceptance/recheck`
with `expected_revision` and task-review permission). This starts a new verification
request and invalidates all prior passes. A change to the tested build requires
new evidence for that build; rechecking never substitutes another commit.

A cancelled or deleted child leaves an incomplete goal requiring human scope
resolution. A duplicate waits for the original's integrated build, then needs its
own evidence. Missing service configuration, a missing build and missing probes
all keep the goal open. This procedure provisions no environments, upstream
credentials, deployments or background processes.
