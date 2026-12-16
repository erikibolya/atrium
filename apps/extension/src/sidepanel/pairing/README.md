# Extension pairing/connect screen (`apps/extension/src/sidepanel/pairing`)

P6-05 extension-side pairing integration for the Atrium Capture side panel.

- `pairing.ts` validates the server URL + scoped PAT created by Atrium Desktop Capture
  ("Connect extension"), requests host permission only for the configured Atrium origin, and
  stores the token through the existing `saveConfig` adapter — `chrome.storage.local` only
  (`atrium.config.v1`), never `chrome.storage.sync`, URLs, logs or errors. It also models the
  localized pairing instructions and offline/unverified/connected status.
- `pairing-screen.ts` renders the instruction steps and pairing status inside the side panel's
  "Connect from Atrium Desktop" card using safe DOM APIs (`textContent`, `replaceChildren`).
- The existing Connection form remains the secure config acceptor; `sidepanel.ts` delegates its
  connect flow to `acceptPairingConfig` so host permission is requested for that origin only and
  the token is never echoed after save.
