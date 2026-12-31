# P2-05: offline Linux OpenCode smoke

## Run from the repository root

Use Linux x86-64 with a merged `/usr`, Bubblewrap (`bwrap`) with user and
network namespaces enabled, Node 24 (the official Linux binary works without
external JS packages), Rust stable and the workspace's locked dependencies
already cached. Supply the **actual executable** from `@opencode/cli-linux-x64`
2.5.1, not a package manager shim. Expected SHA-256:
`68a16c6e3c1ee6d1872bfdc8d5f42aeedfed863cfff3fc4a69e895678d9e025b`.

```sh
node crates/atrium-worker/tests/p2_05_real/runner.mjs /absolute/path/to/opencode
```

The path defaults to `/oc251/opencode`. Alternatively, the CI entry point
accepts a pinned npm archive and verifies its SHA-512 before extracting the
single executable. Omit the argument to download the matching package.

```sh
node scripts/ci/opencode-smoke.mjs /absolute/path/to/cli-linux-x64-2.5.1.tgz
```

## Isolation and results

The build runs in your trusted checkout using `cargo test --locked --offline
--no-run` and its normal Cargo cache and build scripts. The launcher selects
the single `p2_05_real` test executable from Cargo JSON by manifest, target
kind, name and source path. OpenCode starts only inside a fresh Bubblewrap
namespace with cleared environment, loopback only, private `/proc`, `/dev`,
`/home` and `/tmp`. The only read-only mounts from outside are `/usr`, Node,
the fixture script, the test executable and the pinned OpenCode executable.
Keep personal files and the checkout outside `/usr`. No Cargo cache, user
profile or checkout mount is needed during the smoke. Missing prerequisites
or unavailable namespaces fail the run; there is no fallback to host execution.

The Rust test is ignored by default and requires the launcher. Require exit
status 0 and the final `Linux OpenCode 2.5.1: ... verified` line.

The runner starts `opencode serve` with an empty working directory, private
profile and random server password. The `deepseek/deepseek-flash` fixture name
selects an OpenAI-compatible provider on an ephemeral loopback port. It emits
fixed text and synthetic token counts without inference, credentials or tools.

1. The worker adapter creates a session, selects the model and agent, submits
   the prompt, receives text over SSE and reads back the transcript and usage.
2. The provider holds a second turn open. Its text event triggers worker
   cancellation. A separate SSE observer must see `session.execution.interrupted`
   for that session and the provider must see its connection close.

This covers the Linux adapter with synthetic provider responses. It provides
no evidence of live provider access, billing accuracy or the separate
[owner-approved WSL acceptance](../../../../docs/tasks/P2.md).
