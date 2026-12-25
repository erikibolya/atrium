/**
 * Copy-paste mount snippets for the P6-01 shell/orchestrator. Everything Studio needs lives under
 * `apps/desktop/src/modules/studio/**`; no shared shell files are modified by this task.
 */
export const studioMountSnippet = `import { StudioModule, createStudioApi, createFetchTransport, studioRouteDescriptor } from "./modules/studio";

// Shell owns auth/CSRF/token injection; the Studio adapter never holds credentials.
const studioApi = createStudioApi(
  createFetchTransport({
    baseUrl: serverUrl,
    fetchImpl: fetch,
    headers: async () => ({
      ...(await shellAuth.csrfHeaders()),   // X-CSRF-Token for cookie sessions
      ...(await shellAuth.bearerHeaders()), // Authorization: Bearer ... for PAT profiles (never logged)
    }),
  }),
);

// window label "studio" -> product name "Atrium Design" (see studioRouteDescriptor)
<StudioModule
  api={studioApi}
  locale={shellLocale} // "en" | "cs"
  initialProjectId={routeParams.projectId}
  initialStudyId={routeParams.studyId}
  runtime={{
    session: auth.session,
    projects: projects,
    openTask: (taskId, projectId) => openTaskInHub(taskId, projectId),
    openModule: (module, ctx) => openWindow(module, ctx),
    connectionSlot: <StatusBarConnectionSlot />,
  }}
  visualProofCompare={VisualProofCompare} // optional: P5-06 @atrium/ui component
  onHandoffCreated={(response) => { /* optional Hub cache refresh for implementation task */ }}
  onStudyUpdated={(study) => { /* optional P6-02 realtime cache bridge */ }}
/>
`;

export const studioVisualProofSnippet = `// P5-06 seam: when @atrium/ui exports VisualProofCompare, pass it as a prop.
// Studio renders it with { projectId, studyId, taskId, variantId, implementationTaskId, locale, onOpenTask }.
import { VisualProofCompare } from "@atrium/ui";
<StudioModule api={studioApi} visualProofCompare={VisualProofCompare} />
// Without it, the Proof tab shows an honest handoff seam with the linked task and no fake proof.
`;

/** Optional P4-07 preview origin override (defaults to same-origin relative preview endpoints). */
export const studioPreviewConfigSnippet = `const studioApi = createStudioApi(transport, {
  preview: {
    // Dedicated preview origin (http/https) or omit for same-origin P4-07 routes.
    baseUrl: previewOrigin,
    // Optional route overrides; defaults match P4-07:
    // previewPath:     /api/v1/design/variants/{variantId}/preview
    // screenshotPath:  /api/v1/artifacts/{screenshotArtifactId}/preview (null until artifact exists)
    // rebuildPath:     /api/v1/projects/{projectId}/design/variants/{variantId}/rebuild (POST)
    // requestRebuild:  custom P4-07 recovery hook (e.g. Rust proxy command)
  },
});
`;
