import { createRoot } from "react-dom/client";
import { createFetchTransport, createStudioApi } from "../../src/modules/studio/api";
import { StudioModule } from "../../src/modules/studio/StudioModule";
import { createFetchTransport as hubTransport, createHubApi } from "../../src/modules/hub/api";
import { HubModule } from "../../src/modules/hub/HubModule";
import {
  CaptureModule, createCaptureDesignStudy, createMemoryDraftStorage,
  createTauriCaptureApi, createUnavailableCaptureProvider, parseCaptureErrorEnvelope,
} from "../../src/modules/capture";
import type { StudioSessionView } from "../../src/modules/studio/types";
import "../../src/styles.css";

async function openStudio() {
  const response = await fetch("/api/v1/auth/session", { credentials: "same-origin" });
  if (!response.ok) throw new Error("Missing test session");
  const { csrf_token, account }: StudioSessionView = await response.json();
  if (!csrf_token) throw new Error("Missing test CSRF token");
  const options = { headers: () => ({ "X-CSRF-Token": csrf_token }) };
  const root = createRoot(document.getElementById("root")!);
  const studio = createStudioApi(createFetchTransport(options));
  const hub = createHubApi(hubTransport(options));
  const openTask = (taskId: string, projectId?: string) => root.render(
    <HubModule api={hub} initialTaskId={taskId} initialProjectId={projectId} className="h-screen" />,
  );
  if (location.search === "?capture") {
    const projects = await studio.listProjects();
    const project = projects[0]!;
    const owner = { accountId: account.id, profileId: "test", serverUrl: location.origin };
    // Replace only the native multipart/JSON transport in this test build.
    // The production adapters parse the server's real receipts and snapshots.
    const api = createTauriCaptureApi(async (command, args) => {
      const post = async (path: string, key: string, body: FormData | string) => {
        const headers = new Headers(options.headers());
        headers.set("Idempotency-Key", key);
        if (typeof body === "string") headers.set("Content-Type", "application/json");
        const result = await fetch(path, { method: "POST", headers, body });
        if (!result.ok) throw parseCaptureErrorEnvelope(await result.text(), result.status);
        return result.json();
      };
      if (command === "capture_upload") {
        const upload = args?.request as {
          project_id: string; metadata: unknown; idempotency_key: string;
          media_base64: string; media_mime: string; media_filename: string;
        };
        if (upload.project_id !== project.id) throw new Error("Unexpected project");
        const form = new FormData();
        form.append("metadata", JSON.stringify(upload.metadata));
        const media = Uint8Array.from(atob(upload.media_base64), c => c.charCodeAt(0));
        form.append("media", new Blob([media], { type: upload.media_mime }), upload.media_filename);
        return post(`/api/v1/projects/${project.id}/captures`, upload.idempotency_key, form);
      }
      if (command === "capture_intake_create_task") {
        return post(`/api/v1/captures/${encodeURIComponent(String(args?.captureId))}/task`,
          String(args?.idempotencyKey), JSON.stringify(args?.request));
      }
      throw new Error("Unexpected Capture command");
    }, owner);
    root.render(<CaptureModule className="h-screen" api={api} storage={createMemoryDraftStorage()}
      accountId={owner.accountId} provider={createUnavailableCaptureProvider()}
      runtime={{ ...owner, authStatus: "authenticated", connection: "online", activeProjectId: project.id, projects }}
      createDesignStudy={request => createCaptureDesignStudy(studio, request)}
      onOpenDesignStudy={({ projectId, studyId }) => root.render(
        <StudioModule api={studio} initialProjectId={projectId} initialStudyId={studyId} runtime={{ openTask }} className="h-screen" />,
      )} />);
    return;
  }
  root.render(
    location.search === "?hub"
      ? <HubModule api={hub} className="h-screen" />
      : <StudioModule api={studio} runtime={{ openTask }} pollIntervalMs={500} className="h-screen" />,
  );
}

void openStudio();
