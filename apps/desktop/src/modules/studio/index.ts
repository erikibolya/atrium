export { StudioModule } from "./StudioModule";
export { StudioTaskProof } from "./VisualProofPanel";
export type { StudioModuleProps } from "./StudioModule";
export {
  studioRouteDescriptor,
  parseStudioRouteParams,
} from "./route";
export type { StudioRouteDescriptor } from "./route";
export {
  studioMountSnippet,
  studioVisualProofSnippet,
  studioPreviewConfigSnippet,
} from "./handoff";
export {
  briefProjectDeepLink,
  briefStepDeepLink,
  briefStepRouteQuery,
  designStudyDeepLink,
  designStudyRouteQuery,
  hubTaskDeepLink,
} from "../../lib/deep-links";
export type { BriefStepTarget, DesignStudyTarget } from "../../lib/deep-links";
export { createStudioApi, createFetchTransport } from "./api";
export type { StudioApiOptions, StudioPreviewOptions, StudioFetchTransportOptions } from "./api";
export {
  catalogs,
  createStudioI18n,
  formatDateTime,
  interpolate,
} from "./catalog";
export type {
  StudioI18n,
  StudioMessageKey,
  StudioTranslateParams,
} from "./catalog";
export { StudioI18nProvider, useStudioI18n } from "./i18n";
export {
  StudioApiError,
  type AdapterDescriptor,
  type CreateDesignCommentRequest,
  type CreateDesignDecisionRequest,
  type CreateDesignHandoffRequest,
  type CreateDesignHandoffResponse,
  type CreateBriefDesignStudyRequest,
  type CreateBriefDesignStudyResponse,
  type CreateDesignStudyRequest,
  type CursorPage,
  type DesignBriefLinkTargetState,
  type DesignStudyBriefLinkView,
  type DesignCommentView,
  type DesignDecisionDetailView,
  type DesignDecisionKind,
  type DesignDecisionResponse,
  type DesignGenerationJobState,
  type DesignGenerationJobView,
  type DesignGenerationResponse,
  type DesignHandoffReferenceView,
  type DesignHandoffView,
  type DesignRenderJobState,
  type DesignRenderJobView,
  type DesignRoundState,
  type DesignRoundView,
  type DesignStudioActivityCounts,
  type DesignStudioActivityView,
  type DesignStudyActivityView,
  type DesignStudyDetailView,
  type DesignStudyState,
  type DesignStudyStatus,
  type DesignVariantDetailView,
  type DesignVariantState,
  type DesignVariantStatus,
  type RequestDesignGenerationRequest,
  type RenderLimits,
  type RenderManifest,
  type RenderVariantManifest,
  type RenderVariantRequest,
  type RendererAdapter,
  type RequestDesignRenderRequest,
  type RequestDesignRenderResponse,
  type StudioApi,
  type StudioApiErrorShape,
  type StudioBriefNavigationTarget,
  type StudioListStudiesQuery,
  type StudioLocale,
  type StudioPreviewContext,
  type StudioPreviewDescriptor,
  type StudioPreviewDescriptorArtifact,
  type StudioPreviewRebuildSummary,
  type StudioProjectView,
  type StudioRealtimeEvent,
  type StudioRebuildResponse,
  type StudioRuntimeContext,
  type StudioSessionView,
  type StudioStudySnapshot,
  type StudioTaskView,
  type StudioThemeContext,
  type StudioTransport,
  type StudioTransportRequest,
  type StudioTransportResponse,
  type StudioVisualProofComponent,
  type StudioVisualProofContext,
  type UpdateDesignBriefRequest,
  type VariantDecisionKind,
  type VariantDecisionRequest,
  type StudioFailureClass,
} from "./types";
export { deriveStudioPermissions, principalHasScope, projectRoleFor } from "./permissions";
export type { StudioPermissions } from "./permissions";
export {
  isForbiddenError,
  isNetworkError,
  isNotFoundError,
  isRevisionConflict,
  isRevokedError,
  localizedError,
} from "./errors";
export {
  LIVE_PREVIEW_SAME_ORIGIN_SANDBOX,
  LIVE_PREVIEW_SANDBOX,
  PREVIEW_CSP,
  PREVIEW_REFERRER_POLICY,
  PREVIEW_SANDBOX,
  livePreviewSandbox,
  isSafePreviewUrl,
  sanitizeExternalUrl,
  sanitizePreviewUrl,
} from "./preview";
export { PreviewFrame } from "./PreviewFrame";
export type { PreviewFrameProps } from "./PreviewFrame";
export { VariantStage, VIEWPORT_BOUNDS, VIEWPORT_OPTIONS } from "./VariantStage";
export { BriefPanel, DEFAULT_RENDER_VIEWPORTS, composeBrief, splitBriefConstraints } from "./BriefPanel";
export type { BriefPanelProps, RenderViewportId } from "./BriefPanel";
export { CommentsPanel } from "./CommentsPanel";
export type { CommentsPanelProps } from "./CommentsPanel";
export { DecisionPanel } from "./DecisionPanel";
export type { DecisionPanelProps } from "./DecisionPanel";
export { GenerationPanel, effectiveGenerationState } from "./GenerationPanel";
export type { GenerationPanelProps } from "./GenerationPanel";
export { RenderPanel } from "./RenderPanel";
export type { RenderPanelProps } from "./RenderPanel";
export { VisualProofPanel } from "./VisualProofPanel";
export type { VisualProofPanelProps } from "./VisualProofPanel";
export { StudyListView } from "./StudyListView";
export type { StudyListViewProps } from "./StudyListView";
export { StudyDetail } from "./StudyDetail";
export type { StudyDetailProps, StudyTab } from "./StudyDetail";
