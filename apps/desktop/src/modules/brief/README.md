# Atrium Brief module (`apps/desktop/src/modules/brief`)

P6-06 placeholder shell for the **Atrium Brief** window (code/window label `brief`). It is
deliberately isolated so P8-01 replaces the placeholder body with the authoring domain without
touching window/shell plumbing.

The module owns its EN/CS catalog (`catalog.ts`), route descriptor, placeholder tests and
semantic-token layout primitives. It makes **no API calls**, stores nothing, and never invents
briefs, documents or project data.

## Mounting from the P6-01/P6-05 shell

```tsx
import { BriefModule, briefRouteDescriptor } from "./modules/brief";

<BriefModule
  authStatus={auth.phase} // authenticated | signed_out | offline | loading | ...
  connection={connection} // online | offline | reconnecting | unknown
  project={selectedProject ? { id: selectedProject.id, name: selectedProject.name } : null}
  locale={locale} // "en" | "cs"
  version="0.1.0"
  onBackToHub={() => runtime.native.windowOpen("hub")}
/>
```

- Window lifecycle/navigation is owned by the Rust shell (`windows.rs`, `tray.rs`,
  `deeplink.rs`): `window_open("brief")` creates `index.html?window=brief` lazily, focuses an
  existing window, and `atrium://brief` / `atrium://open?window=brief` deep links are validated
  by the existing P6-01 parser. Capability `capabilities/brief.json` stays `core:default` only.
- Unauthenticated and offline states render a fail-closed gate with no authoring or data; the
  authenticated state shows the explicit P8-01 placeholder copy, planned P8-01 scope, project
  context indicator, connection status and version.
- `briefRouteDescriptor.matches("brief") === true`; `parseBriefRouteParams` accepts optional
  `project_id`/`projectId` query parameters.
