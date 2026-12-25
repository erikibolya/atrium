# P6-07 test-only signing fixture (NOT production)

These files exist only for offline updater verification tests:

- `artifact.bin` — deterministic test payload `atrium-p6-07-test-artifact-v0.2.0\n`.
- `artifact.bin.sig` — base64 minisign `.sig` content created with a throwaway keypair
  generated with the project-local Tauri CLI for P6-07 tests (`--app-version 0.2.0`).
- `test_pubkey.txt` — base64 minisign public key of that throwaway keypair.

The throwaway private key and its password were discarded immediately after signing and are not
present anywhere in this repository. Never use this key for real releases; real signing keys live
only in the owner-approved CI secret store (`docs/release/desktop.md`).
