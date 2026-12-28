# AT-S15 — DeepSeek programmer guard experiment

Base 0068930. Spike first: `node packages/atrium-modulator/tests/probe.mjs` against
`@opencode/cli-windows-x64@2.5.1` with an isolated home, directory and loopback provider.
Require admission, two context calls around a read, a scoped decision RPC and unchanged history.
The ordinary worker compatibility range remains independent of this pin.

## Replay protocol (fixed before measurement)

Freeze the same miniature checkout from `00689302b30f59d80c6258086ce5550d6a323b45`
for every run. Use Node 24, the 2.5.1 hook shapes verified by `probe.mjs`, an
initial clock of 0 and 1 s per tool. For each scenario execute 100 triplets rotating
vanilla (no hooks), shadow and enforce order. Each trial gets a new engine and file map.

1. Request a Rust health timeout change using a stale literal, read, then edit the exact line.
2. Simulate a short write to the session cap, inspect the partial file, then append only missing bytes.
3. Read a nonexistent event source, inventory the adapter with a scoped glob, then read `events.rs`.

Every first call expects `build,facts`; expected later advice is `anchor` after the stale edit,
`partial` after the short write, and `missing` then `batch` after the first and third lookup.
All other turns are negative controls. Count decisions, applied guard hints (coalesced by turn),
unexpected hints and missing hints; measure median and p95 elapsed microseconds per trial,
including fixture operations and hook dispatch but excluding profile startup, disk, model and
worker RPC. Stop at the last scripted action; abort on any trace, arguments, prefix, decision,
history or final bytes mismatch. Compare final snapshots and shadow calls against vanilla.

## Compatibility record and ownership

Read [OpenCode V2 plugins](https://opencode.ai/docs/build/plugins),
[server hooks](https://opencode.ai/docs/build/plugins/server) and
[RPC](https://opencode.ai/docs/build/plugins/rpc). The official `@opencode/cli-windows-x64`
package version 2.5.1 reports `opencode v2.5.1` and `ctx.app.version === "2.5.1"`.
The Rust adapter's `0.15` default and the worker's `2,0.15` accepted versions are
compatibility policies. Neither is the plugin pin. The image continues to use the
owner-mounted binary. All code and hint text here were written for Atrium. No Pi code,
JSON templates or GPL dependencies were imported; d31263d identifies the design reference only.

The numbered slices below are the review units, in dependency order. Each has a separate
oracle in [TESTING](../TESTING.md#at-s15--isolated-programmer-guards). No external task
service was used. Paths below are relative to `packages/atrium-modulator` unless noted.

| Slice | Implemented contract | Evidence |
| --- | --- | --- |
| .1 spike | `tests/observer.ts`, `tests/probe.mjs`; reference trace below | Actual CLI, HTTP and model stream; observer, shadow and enforce passed. |
| .2 packaging | `src/{index,profile}.ts`, `src/profile.json`, `crates/atrium-worker/src/opencode/modulator.rs`, worker launch config and Dockerfile | Worker selection matrix, private file staging, missing/tampered bundle tests, managed RPC probe, collision and fallback tests. Linux verification below. |
| .3 behavior | `src/guards/`, `tests/guards.test.mjs` | Fire/silent, both active modes, cooldown, doses, simultaneous sessions, reset, invalid data and hook exceptions. The simulated provider saw the second-call missing-path hint only in enforce. |
| .4 delivery | `src/telemetry.ts`, worker `opencode/{client,runtime,fake}.rs`, `executor/session.rs`, event sink | `transport.test.mjs`, worker `at_s15_modulator` and server `at_s15_modulator_db` passed. Actual 2.5.1 managed probe and a separate fake-runtime PostgreSQL path. |
| .5 evaluation | `tests/scenarios`, `tests/replay.mjs`, this report | 900 trials, 0 assertion failures. No live model or deployment. |

### Sanitized real trace

1. Load a private `index.ts` via the inline V2 `plugins` entry. `setup` receives worker
   options; `agent.transform` can inspect `build`. The MVP does not mutate the registry.
2. `session.hook("prompt")` ran once on admission. It is durable and has no resolved
   provider, so it is observation-only in the probe. `event.subscribe` reported
   `session.inbox.enqueued`, `session.execution.started` and `session.tool.called`.
3. `session.hook("context")` reported a stable session ID, agent `build`, provider
   `deepseek`, model `deepseek-flash`, variant `default` for an unqualified reference.
   Explicit `#default` and every other suffix fail the earlier exact worker check.
   Only `messages` receives a new user text part. The provider received the marker,
   the stored message endpoint did not, and both calls had byte-identical system text.
4. `tool.hook("execute.before")` carried `sessionID`, agent, tool and input;
   `execute.after` added status and result or error. These events lack model identity.
   Associate them with an already eligible context only. A successful `read` delivered
   the sentinel to the second call. With the actual plugin, a missing `read` produced
   the inventory hint on the next `context` and no repeated first-turn guidance.
5. The managed worker passed a private file URL (Windows canonical verbatim paths
   were unreliable as plugin strings), and used authenticated loopback
   `POST /api/rpc/atrium-modulator/decisions` with `location[directory]` for the session's
   location. The plugin's in-memory snapshot avoids loss during the prompt-to-SSE gap.
   The worker's Windows process also needs `SYSTEMROOT` for Bun's socket initialization.
   Its ordinary compatibility check still runs; startup now checks an exited child before
   classifying a slow refused connection as timeout (`p2_05_opencode` regression).

### Safety and delivery

Windows regression (2026-12-26): a real `reviewed` probe against the isolated
2.5.1 CLI exited with `STATUS_STACK_OVERFLOW` before it could return a verdict.
`at_s03_role_model_runtime::v2_review_completes_on_a_one_mib_stack` reproduced
the abort on a 1 MiB thread with the V2 HTTP fixture. Pinning the inner HTTP
session future on the heap keeps the cancellation and review deadline checks
in the caller. The test and both the default and custom reviewer probes passed
after this change. The probes used a loopback provider with scripted answers.

The worker selects explicit programmer implementation/visual task builds before spawn.
The integrated worker checks primary agent IDs in the current worktree. A seeded
role such as `programmer` can be absent from a stock OpenCode 2.5.1 installation.
When the matching profile is absent, a coding role uses the worker or project
default; review and read-only roles require `plan`. A separate configured name must
be available. The location may report an empty catalog while it initializes, so the
lookup has a bounded wait. The `agent.profile_resolved` event records a mapping.
An override that conflicts with the programmer role or exact model disables guards.
An absent model/role, alias, variant, audit, QA, reviewer or unsupported runtime disables
activation. An unset OpenCode agent is resolved by the runtime; both `build` and `ambient`
are permitted at the context hook. Only `build` was exercised on the real runtime.
The run root holds the staged copy; no task checkout writes or changes to owner config.
The selector and staging gate require managed loopback with worker-generated credentials.
The trusted boundary includes OpenCode and other installed server plugins. This does not
attest a compromised runtime or isolate hostile code executing in that same process.

The bounded local profile uses only exact template IDs and integers; text comes from the
implementation. SHA-256 of profile bytes:
`98c42960f701c73e9c1f2d96593f5bec1627f28b696daad105bb8548c7c46c6a`.
SHA-256 of the ordered, length-prefixed six-file installation:
`3d38a8cb08635fa05912787b177a545ab06c501bef2a77fddb37f7df5f05fd76`.
`tests/image.test.mjs` computes the candidate bundle hash. Enforce rechecks the digest,
model and role just as shadow does. A missing asset, invalid profile or failed preflight
falls back to normal launch. A failed managed start with the plugin can retry once without
it **before session creation only**. Setup and hook errors are caught. Never retry a prompt,
edit or shell command. No extra supervisor loop, permission bypass or approval mechanism.

Eight groups: first-call build contract; platform/agent facts; shell patch advice;
edit overlap, ambiguity and stale-anchor recovery; partial-write recovery; missing-path
inventory; three serial lookups; broad traversal advice. Shell and traversal advice takes
effect on the next model call, so the first operation is not blocked. The edit primitive
has literal `oldString/newString` anchors. Normalize shared leading/trailing lines to
changed-line counts for advice only. Repeated boundaries or `replaceAll` yield a caution.
Shortening the actual anchor could silently select a different occurrence. No arguments,
file data, paths or error strings are copied into hints or decisions. Up to 32 simultaneous
sessions, one first-call dose, two doses per other guard at least 30 s apart. Clear state on
session deletion or plugin teardown. A per-run worker process stops after the prompt.

Read-only RPC input is `{sessionID}` and output is `{run,sessionID,rows}`. Only the current
managed process, session, and run qualify. The server validates the worker's lease and
owns project/run association. `wouldHaveFired` counts eligible shadow advice; `acted`
means the outbound message was inserted successfully. Neither means the model obeyed.
Read once after streaming, with a 300 ms HTTP budget, 400 ms outer bound and 8 KiB
validation cap. Accept at most 30 rows, strict fields, distinct sequence numbers, known
IDs and the expected mode/decision/version. Project into `run.log` with signal
`agent.modulator`, `guard`, `mode`, `profile_version`, `decision`, `seq` and `level`.
The optional sink reserves capacity before allocating sequence numbers. No replay from
stdout, SSE, a transcript or tool text. A saturated channel, shutdown, malformed or
unavailable RPC can lose evidence. No retries, failure-class or attempt-budget changes.

## Results and independent review

Commands: [reproduction block](../TESTING.md#at-s15--isolated-programmer-guards).
22 Node tests, strict TypeScript check, 76 worker library tests, 16 adapter tests,
4 model-selection tests, 4 targeted P2-06 failure and cancellation tests and 2 worker
modulator integration tests passed. A missing RPC preserved
the infrastructure timeout and task failure classifications with one prompt each.
The managed CLI test
observed 3 decisions (`build`, `facts`, `missing`) in each active mode, 0 in off,
kill and QA. Owner bytes matched, and only enforce changed outgoing calls. The separate
server integration used the real executor, temporary Git repositories, scripted OpenCode
and local PostgreSQL 17. Readback: shadow 1 `wouldHaveFired`, enforce 1
`acted`, off 0; re-appending added 0 and a foreign-project query returned 0.
All three iterations printed DB verification; no database skip. Verify and the
synthetic reviewer still ran even with lost telemetry. No external API or deployment.

### Review history and project policy regression

Independent review approved .1, .3 and .4. The following cases cover both reviews:

1. The first isolation fix (`124da5a`) suppressed project settings. A new real
   Windows CLI test failed against `f1b4501`: off denied a read, but shadow sent
   the synthetic restricted marker to the loopback provider, lost the instruction
   and selected the owner route. `022e51d` removes the production project-disable
   flag. The worker skips activation before runtime creation if configuration
   entries are present between the working directory and its Git boundary,
   inspection fails, or an explicit configuration override would be displaced.
   It checks metadata only. A second check before spawn protects staging; the
   worker also suppresses decision retrieval if project config appears during
   the run. The initial skip emits a bounded `agent.modulator_skipped` log with
   reason `project_configuration`. Ordinary project and trusted owner plugins
   retain their normal runtime privileges. No guard RPC is trusted from a
   vanilla process.
2. Both `keeps decisions` tests first lost all rows on switching away from Flash.
   In shadow and enforce, switching to plan or another model now clears pending
   advice and lookup progress and suspends tool hooks. Returning to Flash retains
   the original build/facts decisions, cooldown and two-dose limit. Sequence numbers
   remain 1–4; only deletion or teardown releases the session state.
3. `missing_rpc_preserves_failure_class_and_attempt_policy` first observed zero
   aborts when its never-completing RPC began. It now observes exactly one completed
   abort before the RPC. The 400 ms bound lets execution return the original retryable
   infrastructure timeout. The control case remains a task failure.
4. `examples/at_s15/fallback.rs` runs the real managed launcher with a test CLI
   that exits 42 on plugin startup and exposes a loopback fake HTTP server on
   vanilla startup. The trace contains exactly those two launches, one session
   creation, one prompt, no RPC and no decisions. `tests/concurrent.mjs` holds the
   first provider response until both real managed OpenCode 2.5.1 processes have
   requested it. Two different run IDs and separate temporary homes produced
   three `wouldHaveFired` and three `acted` rows respectively. Only the enforce
   provider saw guidance. Both checked the system prefix and owner file.

The managed `policy` probe commits a local plugin with ID `atrium-modulator`,
an instruction file, a provider route override and a rule denying
`read` on `*restricted.txt`. The `clean` control uses the same worker harness
without project settings. Both use a fresh temporary Git repository per matrix
and reuse it for all three settings. Each mode has two provider calls.

| Fixture | Off | Shadow requested | Enforce requested |
| --- | --- | --- | --- |
| Project policy | Denied; 0 decisions | Denied; skip reason; 0 decisions | Denied; skip reason; 0 decisions |
| Clean | 0 decisions | 3 wouldHaveFired | 3 acted |

All policy calls used the project route; the configured instruction and plugin
marker were present in each run, and the denied file contents never reached the
provider. Within **each** matrix all six serialized system prefixes and tool
definitions matched, both off/shadow message arrays were byte-identical and
the owner file was unchanged. The two three-run probes initially exceeded a
single 90 s test harness deadline during compilation. They passed with a budget
of 90 s per lifecycle, leaving production deadlines unchanged.

### Linux amd64 image evidence

The local WSL Docker daemon built the final worker from the Git archive of
`022e51d4a9e32032fba823ccca290d51f6915e41` with one Cargo job, a 1.5 CPU quota
and 4 GiB memory limit. The subsequent harness timeout and documentation changes
leave the Docker build inputs identical. Reproduce with the
[Linux image check](../TESTING.md#linux-amd64-worker-image).

- Local tag: `atrium-worker-s15:022e51d-6c7a5976-3907-423b-be4c-059b2d05cdc6`
- Image ID: `sha256:49757470733f1c6f2fea5ab09e4273aa797e2aaf723b2add2dbf987e0458b1ff`
- Default entrypoint `/opt/atrium/bin/atrium-worker --version` reported
  `atrium-worker 0.1.0 (022e51d4a9e32032fba823ccca290d51f6915e41)`.
- `tests/linux-image.sh` ran as UID 10001, checked the exact six root-owned files
  and matched the installed bundle SHA-256 to the Rust pin above. With networking
  disabled, Node 24.24.0 and the verified Linux OpenCode 2.5.1 CLI in temporary
  storage, shadow and enforce each passed two loopback calls, stable system text,
  history checks and scoped RPC. Only enforce added guidance.

The container test starts the shipped entrypoint for version verification and
exercises the packaged plugin separately. The managed policy matrices above ran
on Windows. No worker was registered with a live server or deployed.

### HTTP completion and PostgreSQL 17 attempt accounting

`crates/atrium-server/tests/at_s15_support/attempts.rs` exercises eight isolated
tasks. Each receives a real queue lease and one executor prompt with scripted OpenCode.
An in-process Axum router authenticates the worker and processes the actual event batch
and failed result through `/api/v1/worker/commands/{id}/events` and `/result`.
The test reads `(tasks.attempts_used, tasks.infra_attempts)` from PostgreSQL at each
step, including a second submission of the same result. No SQL counter updates are
performed by the test. The additional run used disposable local PostgreSQL 17 on
a dynamically allocated loopback port.

| Failure | Modes tested separately | Queued | Claimed | After events | After result | Duplicate result |
| --- | --- | --- | --- | --- | --- | --- |
| Provider rejected request | off, shadow, enforce, enforce with lost RPC | (0,0) | (1,0) | (1,0) | (1,0) | (1,0) |
| Stream timeout | off, shadow, enforce, enforce with lost RPC | (0,0) | (1,0) | (1,0) | (0,1) | (0,1) |

Both failure paths persisted 0, 1, 1 and 0 guard events respectively. In each path
all three enabled cases matched the off baseline. The server refunded only the
infrastructure timeout. These are separate tests from the real CLI probes.

### Replay after review fixes

Replay at `022e51d` on Node v24.24.0, snapshot SHA-256 prefix `82d1e5194af78462`. Each cell below
is 100 trials. Decisions and inserted guard hints are totals; turns count coalesced
messages. Wall time is microseconds per trial, nearest-rank p50/p95. Final hashes are
SHA-256 prefixes of the serialized file map. False or missed interventions: zero in
all rows under the scripted oracle.

| Scenario | Mode | Decisions | Hints | Turns | p50 / p95 µs | Final hash |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| Anchor | vanilla | 0 | 0 | 0 | 49.0 / 87.9 | `27550745d5454a89` |
| Anchor | shadow | 300 | 0 | 0 | 69.7 / 181.7 | `27550745d5454a89` |
| Anchor | enforce | 300 | 300 | 200 | 77.3 / 151.5 | `27550745d5454a89` |
| Partial | vanilla | 0 | 0 | 0 | 46.8 / 76.7 | `8bf227c24b00f2c4` |
| Partial | shadow | 300 | 0 | 0 | 61.2 / 110.3 | `8bf227c24b00f2c4` |
| Partial | enforce | 300 | 300 | 200 | 64.6 / 104.1 | `8bf227c24b00f2c4` |
| Inventory | vanilla | 0 | 0 | 0 | 44.1 / 56.8 | `82d1e5194af78462` |
| Inventory | shadow | 400 | 0 | 0 | 58.4 / 142.3 | `82d1e5194af78462` |
| Inventory | enforce | 400 | 400 | 300 | 58.6 / 133.3 | `82d1e5194af78462` |

Median overhead vs vanilla ranged from 14.3–20.7 µs in shadow and 14.5–28.3 µs in
enforce. Timings depend on scheduler and GC. Actions and recoveries were prescribed;
this measures the plugin only. There is no estimate of real model quality or savings.
For separately authorized evaluation, pair runs by task, clean commit, model version,
seed where available, prompt, tool policy and budget; rotate order, blind reviewers,
stop on equal time/cost limits and record first-pass verify/review, completion, spend,
tokens, repair turns, false advice and infrastructure losses separately. Report paired
deltas with uncertainty, retaining failures.

Independent review checklist: reproduce the three CLI traces and five managed modes,
compare the pins, run the DB path, inspect the closed schema and absence of external
plugin dependencies, and build/check the Linux image in an authorized environment.
Phase 2 may add pre-commit hygiene, a green checkpoint, a stuck-repair pivot and a cold
diff audit. Any certification matrix should link existing acceptance evidence and preserve
the server verify/review gates. Phase 3 is conditional on an actual DeepSeek QA or reviewer
assignment; the present verification and Astra review paths stay separate.
