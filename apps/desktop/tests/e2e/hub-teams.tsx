import { createRoot } from "react-dom/client";
import { App } from "../../src/app/App";
import type { ApiResponse } from "../../src/lib/runtime/types";
import { createFakeRuntime } from "../helpers/fake-runtime";
import { makeRuntimeServer, makeRuntimeSession } from "../p6_05_runtime_fakes";
import "../../src/styles.css";

declare global {
  interface Window {
    readTeamFixture(path: string): Promise<ApiResponse | null>;
    writeTeamFixture(path: string, body: unknown): Promise<ApiResponse>;
  }
}

const params = new URLSearchParams(location.search);
const locale = params.get("locale") === "cs" ? "cs" : "en";
const session = makeRuntimeSession();
const kind = params.has("pat") ? "pat" : "session";
if (kind === "pat") {
  session.principal.kind = kind;
  session.principal.project_ids = session.available_projects!.map(project => project.id);
  session.principal.read_only = true;
  delete session.csrf_token;
} else {
  session.account.global_role = session.principal.global_role = "member";
  for (const project of session.available_projects!) project.role = "member";
}
const server = makeRuntimeServer({ authSession: session, preferencesLocale: locale });
const fake = createFakeRuntime({
  initialAuth: "authenticated", credentialKind: kind, session, settings: { locale },
  apiHandler: async request => {
    if (request.method === "POST" && /^\/api\/v1\/projects\/[^/]+\/(tasks|intake)$/.test(request.path)) {
      return window.writeTeamFixture(request.path, request.body);
    }
    if (request.method === "GET" && /^\/api\/v1\/(projects|tasks)\//.test(request.path)) {
      const response = await window.readTeamFixture(request.path);
      if (response) return response;
    }
    return server.handler(request);
  },
});

// Send the same native auth notification as a sign-in from another window.
window.addEventListener("fixture-account-change", () => {
  const id = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03";
  Object.assign(session.account, { id, display_name: "Another member", email: "other@example.test" });
  session.principal.account_id = id;
  fake.emit("atrium://auth-changed", { profile_id: fake.state.activeProfileId, status: "authenticated" });
});
createRoot(document.getElementById("root")!).render(
  <App runtime={fake.runtime} initialSettings={fake.state.settings} />,
);
