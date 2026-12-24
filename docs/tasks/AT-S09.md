# AT-S09 — Instance-wide default role models

Status: implemented and verified against an isolated PostgreSQL 17.12 test cluster; awaiting
independent review.

## Scope

Introduce one server-side setting shared by all projects of an Atrium instance that stores default
OpenCode model references and variants for the four canonical roles:

| Role | Model | Variant |
|---|---|---|
| `orchestrator` | `openai/gpt-6.3-astra` | `high` |
| `reviewer` | `openai/gpt-6.3-astra` | `high` |
| `programmer` | `deepseek/deepseek-flash` | `null` |
| `qa` | `deepseek/deepseek-flash` | `null` |

Only model references and variants are stored. Provider credentials, API keys and other
authentication data are not part of the schema, request DTOs, audit metadata or responses.

## Implementation

- Migration `crates/atrium-server/migrations/0050_global_role_model_defaults.sql` creates the
  `instance_settings` singleton (optimistic revision) and `instance_role_model_defaults`
  (`role_key`, `model`, `variant`, `updated_at`) tables, seeds the built-in defaults idempotently
  and deliberately leaves explicit `roles.model` / `agent_instances.model` exceptions untouched.
- Contracts `crates/atrium-contracts/src/model_defaults.rs` define the strict read/update/patch
  DTOs, built-in defaults, strict model/variant/secret validation and pure role/agent inheritance
  resolution (explicit agent override > explicit role override > instance default). Model
  references must be plain `provider/id` (optionally extra `/`-separated ID segments); URL
  userinfo, query strings, percent-encoding, `#variant` suffixes, spaces/control characters and
  secret-looking values are rejected as credential-bearing or malformed before persistence.
- Server module `crates/atrium-server/src/model_defaults/` implements
  `GET|PUT|PATCH /api/v1/settings/model-defaults` under the versioned `/api/v1` base, weak ETag
  revisions, mandatory `expected_revision`/`If-Match` preconditions with `409 revision_conflict`
  on stale revisions, transaction-scoped advisory/row locking, and an atomic additive
  `instance.model_defaults.updated` audit row. Reads load settings and all role rows in one SQL
  statement/snapshot so roles and revision can never originate from different committed versions.
- Inheritance is implemented in runtime paths, not only in migration comments: project role and
  agent HTTP read models expose additive `effective_model` resolved from explicit
  project overrides or instance defaults; `run_task` worker payloads carry additive
  `agent_model`/`reviewer_model` references resolved the same way, and the worker passes them to
  the corresponding `OpenCode` sessions while preserving explicit overrides verbatim.
- Authorization: any active account-backed principal may read; mutations require a global
  `owner`/`admin` account, cookie CSRF protection or a PAT with `ops:admin` (read-only PAT denied);
  project `manager` and ordinary `member` principals are rejected with `403 forbidden`.

## Acceptance mapping

`crates/atrium-server/tests/at_s09_model_defaults_http.rs` (real PostgreSQL, skipped only when no
`TEST_DATABASE_URL`/`DATABASE_URL` is provided by the environment):

1. `model_defaults_persist_across_restart_and_restrict_mutations_to_global_admins` — all four
   role values and revisions are read from PostgreSQL after a fresh router/`AppState` (restart),
   member and project-manager writes are rejected, CSRF is required, owner/admin and `ops:admin`
   PAT writes persist and audit, read-only PAT and agent tokens are denied.
2. `model_defaults_validate_models_variants_and_reject_stored_credentials` — malformed model
   references, `#variant` suffixes, empty/too-long values, malformed variants, secret-looking
   models/variants, unknown roles and `api_key` credential fields are rejected with no state or
   audit change; the schema exposes no credential columns.
3. `model_defaults_reject_credential_bearing_references_on_put_and_patch_without_side_effects` —
   starting from a non-default persisted revision and audit row, URL userinfo, query-string,
   percent-encoded and token references in models and variants are rejected through both `PUT`
   and `PATCH` with `validation_failed` and no echoed credentials; after every rejection the GET
   view, persisted role rows, direct `instance_settings.revision` and audit rows are unchanged.
4. `model_defaults_enforce_revision_conflicts_and_serialize_concurrent_writes` — a missing
   revision precondition (`expected_revision` and no usable `If-Match`, including `*`) is rejected
   with `validation_failed` and no state/audit change; stale `expected_revision`, stale
   `If-Match`, current `If-Match` and two concurrent writers with the same expected revision (one
   success, one `409 revision_conflict`) behave deterministically.
5. `defaults_inherit_into_project_roles_agents_and_run_payloads_preserving_overrides` — project
   role/agent JSON exposes inherited defaults for all four roles, explicit project role and agent
   overrides stay authoritative, changing instance defaults propagates to non-overridden
   roles/agents and to subsequent `run_task` worker payloads (`agent_model`/`reviewer_model`).
6. `migration_0030_seeds_defaults_and_preserves_explicit_project_exceptions` — migration seeds the
   defaults, preserves explicit existing project role/agent model overrides, is re-runnable and
   preserves operator-modified defaults.

`crates/atrium-contracts/src/model_defaults.rs` unit tests cover defaults, strict
model/variant/credential validation, PATCH explicit-null vs omitted variant semantics and
inheritance precedence.

## Verification evidence

Targeted checks run in this worktree:

```bash
cargo test -p atrium-contracts model_defaults
# 6 passed; 0 failed

# Dedicated disposable cluster from the project-local PostgreSQL 17.12 binaries
# (data under the worker scratch directory, trust auth on 127.0.0.1:55441, no stored credentials).
TEST_DATABASE_URL='postgres://atrium@127.0.0.1:55441/atrium_test' \
DATABASE_URL='postgres://atrium@127.0.0.1:55441/atrium_test' \
cargo test -p atrium-server --test at_s09_model_defaults_http -- --nocapture
# running 6 tests
# test model_defaults_enforce_revision_conflicts_and_serialize_concurrent_writes ... ok
# test model_defaults_validate_models_variants_and_reject_stored_credentials ... ok
# test model_defaults_reject_credential_bearing_references_on_put_and_patch_without_side_effects ... ok
# test defaults_inherit_into_project_roles_agents_and_run_payloads_preserving_overrides ... ok
# test model_defaults_persist_across_restart_and_restrict_mutations_to_global_admins ... ok
# test migration_0030_seeds_defaults_and_preserves_explicit_project_exceptions ... ok
#
# test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.48s
```

```bash
cargo clippy -p atrium-contracts -p atrium-server --all-targets -- -D warnings
# passed
```

Each of the six tests created its own uniquely named database through the real-PostgreSQL fixture
and dropped it on cleanup; no skip message was emitted.

The supervisor's `cargo test --workspace --all-targets` is authoritative for the full workspace
and is intentionally not run manually by the task worker.
