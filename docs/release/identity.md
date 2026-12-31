# Atrium source identity inventory (P8-05)

Working inventory only. No publication, owner approval, domain verification or retirement is
recorded here. From the repository root with Node 24:

```sh
node scripts/release/identity.mjs
node --test scripts/release/identity.test.mjs
```

The first command reads local source files and exits nonzero on the first mismatch. Tests
mutate disposable copies. Neither command builds, signs, publishes or contacts a service.
Keep the relevant row current when changing a version. Each track advances independently;
“v2” in the [draft notes](RELEASE_NOTES_V2.md) describes the product generation.

| Track | Version | Sources compared |
|---|---|---|
| desktop | 0.1.8 | `@atrium/desktop`, Tauri config, `atrium-desktop` Cargo manifest and lock |
| extension | 0.1.0 | `@atrium/extension` and Chrome MV3 manifest |
| server | 0.1.0 | Workspace package, `atrium-server` inheritance and root Cargo lock |
| ops | 0.1.0 | `@atrium/ops` web package |

All three npm packages include the lockfile header and root package in the comparison.
The gate assumes the current three-part numeric versions and source layouts. Review it
when introducing prereleases, new Cargo field syntax, different window declarations or
additional icon targets.

## What is present

- **Atrium** is the Tauri product, Hub and HTML title. Bundle description: Atrium Desktop;
  publisher: Erik Ibolya; identifier: `dev.erikibolya.atrium`. Native Studio, Capture and
  Brief windows use **Atrium Design**, **Atrium Capture** and **Atrium Brief**.
- `apps/desktop/src-tauri/icons/`: `32x32.png`, `128x128.png`, `128x128@2x.png`
  and `icon.png` are 32, 128, 256 and 512 px square respectively. `icon.ico` is in the
  bundle and referenced by the Windows NSIS installer.
- **Atrium Capture** names the MV3 extension, toolbar action and side panel. Both icon
  maps reference `apps/extension/icons/{16,32,48,128}.png` at the matching square sizes.
  The overlay adds “— annotate”; the offscreen page adds “recorder”.
- **Atrium Ops** is the admin web page title. Neither web entry point checked here
  declares a favicon. Icon checks cover references, PNG headers and dimensions and the
  ICO directory header. Pixel integrity, visual quality and final artwork need review.
- [MIT licence](../../LICENSE): copyright (c) 2026 Erik Ibolya. The gate checks key
  licence clauses, bundle copyright and package declarations. The [README](../../README.md)
  and draft notes name AgentAtrium and Redline. No standalone third-party notice file
  was found in the tracked inventory. Before distribution, reconcile shipped dependencies,
  fonts, artwork and reused predecessor material against their licences; include required
  texts and attributions with each artifact. This review remains open.

## Migration and owner decisions

1. Confirm domain rights, trademark, publisher, app ID, final marks, typography, token
   palette, favicon and website scope. An ID change can separate installer and updater
   identity, WebView data and keyring targets. Before changing it, document old/new paths,
   back up user data, plan reauthentication, test migration and rollback on a disposable
   profile, and verify signed channel targeting. Keep credentials out of migration reports.
2. Follow the [migration guide](../cutover/LEGACY_IMPORT.md) and
   [feature inventory](../FEATURE_INVENTORY.md). Verify sanitized dry-run counts, account
   and access mappings, artifact hashes and Proposed knowledge before accepting an import.
   The Rust control plane and desktop replace the AgentAtrium .NET/Blazor stack. Capture
   and Design take over visual workflows; standalone Redline services, MCP, file sessions,
   tray/bridge and automatic merge are outside the replacement scope.
3. Keep both predecessors read-only for fallback. Require verified imports, burn-in,
   restore and rollback evidence, no remaining runtime dependency, history secret scans
   and explicit owner authorization before archival or declaring Redline retired. Record
   approval, scope, revision, date and read-only verification per the
   [cutover checklist](../cutover/CUTOVER.md).
4. On the exact candidate, refresh the draft notes, run CI on `dev`, docs, token,
   dependency and secret checks, extension and Ops builds, and the separate
   `node scripts/desktop-release/check.mjs` packaging checks. Follow the
   [desktop runbook](desktop.md) for channel, signature, hash, commit and clean-profile
   installation/update checks. Attach evidence and obtain explicit owner approval for
   `main`, tag and publication. A successful inventory check grants no authorization.
