import { createRoot } from "react-dom/client";
import { App } from "../../src/app/App";
import { createFakeRuntime, createFakeSession } from "../helpers/fake-runtime";
import "../../src/styles.css";

// Use the runtime shell and the real design system, isolated from the owner's desktop profile.
const storageKey = "atrium-test:theme";
const session = createFakeSession();
session.account.display_name = "Theme tester";
const fake = createFakeRuntime({
  initialAuth: "authenticated",
  session,
  settings: { theme_preference: sessionStorage.getItem(storageKey) ?? "atrium-dark" },
  apiHandler(request) {
    const path = new URL(request.path, location.origin).pathname;
    const values: Record<string, unknown> = {
      "/api/v1/projects": { items: [], next_cursor: null, has_more: false },
      "/api/v1/auth/session": session,
      "/api/v1/me/preferences": {
        schema_version: 1, revision: 1, theme_id: "atrium-dark", density: "compact",
        locale: "en", layout: {}, custom_themes: [],
      },
      "/api/v1/me/notifications/unread-count": { unread_count: 0 },
      "/api/v1/me/notifications": { items: [], next_cursor: null, has_more: false },
    };
    const body = values[path];
    return {
      status: body ? 200 : 404,
      body: JSON.stringify(body ?? { error: { code: "not_found", message: "Unknown route." } }),
      content_type: "application/json",
    };
  },
});
const save = fake.bridge.settingsUpdate;
fake.bridge.settingsUpdate = async (patch) => {
  const updated = await save(patch);
  if (patch.theme_preference) sessionStorage.setItem(storageKey, updated.theme_preference);
  return updated;
};
createRoot(document.getElementById("root")!).render(
  <App runtime={fake.runtime} initialSettings={fake.state.settings} />,
);
