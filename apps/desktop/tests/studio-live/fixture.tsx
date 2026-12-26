import { createRoot } from "react-dom/client";
import { createFetchTransport, createStudioApi } from "../../src/modules/studio/api";
import { StudioModule } from "../../src/modules/studio/StudioModule";
import { createFetchTransport as hubTransport, createHubApi } from "../../src/modules/hub/api";
import { HubModule } from "../../src/modules/hub/HubModule";
import "../../src/styles.css";

async function openStudio() {
  const response = await fetch("/api/v1/auth/session", { credentials: "same-origin" });
  if (!response.ok) throw new Error("Missing test session");
  const { csrf_token } = await response.json();
  const options = { headers: () => ({ "X-CSRF-Token": csrf_token }) };
  createRoot(document.getElementById("root")!).render(
    location.search === "?hub"
      ? <HubModule api={createHubApi(hubTransport(options))} className="h-screen" />
      : <StudioModule api={createStudioApi(createFetchTransport(options))} pollIntervalMs={500} className="h-screen" />,
  );
}

void openStudio();
