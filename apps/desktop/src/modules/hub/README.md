# Hub module (`apps/desktop/src/modules/hub`)

Self-contained P6-03 Hub/Board module: projects, board, task detail with run evidence/review,
knowledge curation, metrics summary, and synced theme/preferences editor. The module owns its
message catalogs (EN/CS), API adapter, permissions projection and tests, and only depends on
existing `@atrium/ui`, `@atrium/tokens`, React and Lucide dependencies.

## Mounting from the P6-01 shell

```tsx
import { HubModule } from "./modules/hub";
import { createHubApi, createFetchTransport } from "./modules/hub/index";

// Delegate auth/CSRF/token handling to the shell's chosen transport. Tokens never enter this
// module; the transport may be a direct fetch with shell headers or a Rust proxy adapter.
const hubApi = createHubApi(
  createFetchTransport({
    baseUrl: serverUrl,
    fetchImpl: fetch,
    headers: async () => ({
      ...(await shellAuth.csrfHeaders()), // X-CSRF-Token for cookie sessions
      // For PAT profiles the shell can inject Authorization: Bearer ... here; never log it.
      ...(await shellAuth.bearerHeaders()),
    }),
  }),
);

<HubModule
  api={hubApi}
  locale="en" // fallback until synced preferences load; server/cache locale wins
  initialProjectId={routeParams.projectId}
  initialTaskId={routeParams.taskId}
  onOpenModule={(module, context) => openWindow(module, context)}
  onPreferencesSynced={(prefs) => {
    // Optional: mirror preference/custom themes into the shell ThemeProvider.
  }}
  connectionSlot={<StatusBarConnectionSlot />}
/>
```

- Route descriptor: `hubRouteDescriptor` (`id: "hub"`, `windowLabel: "hub"`,
  `matches("hub") === true`, `component: HubModule`).
- Deep links may pass `initialProjectId` / `initialTaskId` / `initialView`
  (`board|knowledge|metrics|theme`).
- `HubModule` includes a controlled `ThemeProvider` from `@atrium/ui` fed by synced
  preferences; when mounted inside the shell's own `ThemeProvider`, the inner provider applies
  the synced preference/custom themes to the document root for the Hub subtree.
- Custom themes are validated with `@atrium/tokens` (`validateTheme`, `checkThemeContrast`) and
  synced through `GET/PUT /api/v1/me/preferences` with `ETag`/`If-Match` revision checks. The
  non-secret appearance cache (`createBrowserPreferencesCache`, localStorage key
  `atrium.hub.preferences.v1`) is used for startup/offline fallback only; tokens are never cached.
- For P6-02 realtime integration, pass the shared connection indicator through `connectionSlot`
  and refresh views by changing the `api` instance or remounting with updated keys when a
  `stream.reset`/revocation event requires an authoritative snapshot refetch.
