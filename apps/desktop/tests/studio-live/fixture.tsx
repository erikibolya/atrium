import { createRoot } from "react-dom/client";
import { createFetchTransport, createStudioApi } from "../../src/modules/studio/api";
import { StudioModule } from "../../src/modules/studio/StudioModule";
import "../../src/styles.css";

async function openStudio() {
  const response = await fetch("/api/v1/auth/session", { credentials: "same-origin" });
  if (!response.ok) throw new Error("Missing test session");
  const { csrf_token } = await response.json();
  const api = createStudioApi(createFetchTransport({
    headers: () => ({ "X-CSRF-Token": csrf_token }),
  }));
  createRoot(document.getElementById("root")!).render(
    <StudioModule api={api} pollIntervalMs={500} className="h-screen" />,
  );
}

void openStudio();
