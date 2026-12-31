/** Mount examples for the shell. Use the same signed-in profile for Studio and proof. */
export const studioMountSnippet = `import { StudioModule, StudioTaskProof, createStudioApi, studioRouteDescriptor } from "./modules/studio";
import { createStudioBridgeTransport } from "./app/runtime/module-clients";

const studioApi = createStudioApi(createStudioBridgeTransport(apiClient));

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
  visualProofSlot={context => <StudioTaskProof client={apiClient} context={context} />}
  onHandoffCreated={(response) => { /* optional Hub cache refresh for implementation task */ }}
  onStudyUpdated={(study) => { /* optional P6-02 realtime cache bridge */ }}
/>
`;

export const studioVisualProofSnippet = `// StudioTaskProof loads the approved implementation task's evidence on demand.
// VisualProofCompare receives validated data and temporary blob URLs from the account-bound client.
import { StudioModule, StudioTaskProof } from "./modules/studio";
<StudioModule api={studioApi} visualProofSlot={context => <StudioTaskProof client={apiClient} context={context} />} />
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
