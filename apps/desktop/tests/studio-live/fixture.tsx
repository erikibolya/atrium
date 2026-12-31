import { createRoot } from "react-dom/client";
import { createFetchTransport, createStudioApi } from "../../src/modules/studio/api";
import { StudioModule } from "../../src/modules/studio/StudioModule";
import { StudioTaskProof } from "../../src/modules/studio/VisualProofPanel";
import { AtriumApiClient } from "../../src/lib/api/client";
import { bytesToBase64 } from "../../src/modules/capture/draft";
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
  // Only the native invoke is replaced here. Keep the production JSON parser, descriptor
  // checks, binary response fields, media verification and object URL lifetime.
  const proofClient = new AtriumApiClient({
    async request(_profile, request) {
      if (request.method !== "GET" || !request.path.startsWith("/api/v1/")) throw new Error("Expected a proof read");
      const result = await fetch(request.path, { mode: "same-origin", credentials: "same-origin", redirect: "error" });
      const binary = request.response_binary && result.ok;
      return {
        status: result.status,
        body: binary ? "" : await result.text(),
        body_base64: binary ? bytesToBase64(new Uint8Array(await result.arrayBuffer())) : null,
        content_type: result.headers.get("content-type"),
        preview_state: result.headers.get("x-atrium-preview-state"),
      };
    },
  });
  const openTask = (taskId: string, projectId?: string) => root.render(
    <HubModule api={hub} proofClient={proofClient} initialTaskId={taskId} initialProjectId={projectId} className="h-screen" />,
  );
  const query = new URLSearchParams(location.search);
  if (query.has("proof")) return openTask(query.get("proof")!, query.get("project")!);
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
        <StudioModule api={studio} initialProjectId={projectId} initialStudyId={studyId} runtime={{ openTask }}
          visualProofSlot={context => <StudioTaskProof client={proofClient} context={context} />} className="h-screen" />,
      )} />);
    return;
  }
  root.render(
    location.search === "?hub"
      ? <HubModule api={hub} proofClient={proofClient} className="h-screen" />
      : <StudioModule api={studio} runtime={{ openTask }} pollIntervalMs={500}
        visualProofSlot={context => <StudioTaskProof client={proofClient} context={context} />} className="h-screen" />,
  );
}

void openStudio();
