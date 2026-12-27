export { CaptureModule } from "./CaptureModule";
export type { CaptureModuleProps } from "./CaptureModule";
export { captureRouteDescriptor } from "./route";
export type { CaptureRouteDescriptor } from "./route";
export { CaptureEditor } from "./CaptureEditor";
export type { CaptureEditorProps } from "./CaptureEditor";
export {
  CaptureSetup,
  CAPTURE_THUMBNAIL_REFRESH_MS,
  MAX_CAPTURE_THUMBNAIL_WIDTH,
  MAX_CAPTURE_THUMBNAIL_HEIGHT,
} from "./CaptureSetup";
export type { CaptureSetupProps } from "./CaptureSetup";
export { CaptureI18nProvider, useCaptureI18n } from "./i18n";
export {
  CAPTURE_CATALOGS,
  CAPTURE_DEFAULT_LOCALE,
  CAPTURE_LOCALES,
  createCaptureI18n,
  translateCapture,
} from "./catalog";
export type { CaptureI18n, CaptureMessageKey, CaptureMessageParams } from "./catalog";

export type * from "./types";

export {
  DEFAULT_STROKE_WIDTH,
  DEFAULT_OPACITY,
  MAX_UNDO_DEPTH,
  CAPTURE_ANNOTATION_COLORS,
  annotationColorHex,
  defaultAnnotationStyle,
  createEditorState,
  canUndo,
  canRedo,
  undo,
  redo,
  selectAnnotation,
  createAnnotationFromDrag,
  addShape,
  addAnnotation,
  deleteAnnotation,
  clearAnnotations,
  updateAnnotationNote,
  moveAnnotation,
  replaceAnnotations,
  annotationDisplayName,
  pointerToNormalized,
  dragNormalizedRect,
  clampZoom,
  zoomIn,
  zoomOut,
  toolForKey,
} from "./annotation-state";
export type { AnnotationEditorState, CaptureAnnotationColor } from "./annotation-state";

export {
  SCREENSHOT_IMPORT_ACCEPT,
  MAX_IMPORT_IMAGE_DIMENSION,
  MAX_IMPORT_IMAGE_PIXELS,
  ScreenshotImportError,
  screenshotImportErrorKey,
  detectScreenshotMime,
  importScreenshotFile,
  clipboardImageFile,
} from "./screenshot-import";
export type {
  ScreenshotImportErrorCode,
  ScreenshotImportMime,
  ScreenshotImportOptions,
  ClipboardImageSource,
} from "./screenshot-import";

export {
  DESKTOP_DRAFT_SCHEMA_VERSION,
  MAX_IMAGE_BYTES,
  MAX_VIDEO_BYTES,
  MAX_TRACE_BYTES,
  MAX_DRAFT_IDEMPOTENCY_KEY_LENGTH,
  CaptureDraftValidationError,
  parseMediaDataUrl,
  isValidRegion,
  createScreenshotDraft,
  createVideoDraft,
  validateDesktopDraft,
  assertValidDesktopDraft,
  applyDraftEdits,
  draftToUploadMetadata,
  buildUploadParts,
  draftToEvidence,
  evidenceToDraft,
  bytesToBase64,
} from "./draft";
export type { CreateDraftOptions, DraftEditPatch, UploadMetadataOptions } from "./draft";

export {
  OFFLINE_BUNDLE_VERSION,
  OFFLINE_BUNDLE_KIND,
  OfflineBundleError,
  buildOfflineBundle,
  buildReviewMarkdown,
  buildAiPromptMarkdown,
  serializeOfflineBundle,
  parseOfflineBundle,
  importedDraftsFromBundle,
  mergeImportedDrafts,
  offlineBundleFilename,
} from "./offline";
export type { DesktopOfflineBundle } from "./offline";

export {
  REDACTED,
  redactSecrets,
  redactText,
  redactJsonValue,
  redactDesktopDraft,
  redactTraceJson,
  isSensitiveKey,
} from "./redaction";

export {
  CaptureQueue,
  nextBackoffMs,
  isCaptureContextUploadable,
  captureWaitingReason,
  DEFAULT_BACKOFF_BASE_MS,
  DEFAULT_BACKOFF_MAX_MS,
} from "./queue";
export type { CaptureQueueOptions, CaptureQueueSnapshot } from "./queue";

export { createMemoryDraftStorage, createTauriDraftStorage } from "./storage";
export type { CaptureInvoke, MemoryDraftStorage } from "./storage";

export {
  CaptureApiError,
  toCaptureApiError,
  parseCaptureErrorEnvelope,
  captureErrorKey,
  captureErrorLabel,
  captureErrorParams,
  designStudyErrorKey,
  designStudyErrorLabel,
  isRetryableCaptureError,
} from "./errors";

export {
  parseUploadResponse,
  parseTaskActionResponse,
  createTauriCaptureApi,
} from "./api";

export {
  createUnavailableCaptureProvider,
  createTauriCaptureProvider,
} from "./provider";

export {
  MAX_DESIGN_STUDY_TITLE_LENGTH,
  defaultCaptureDesignStudyTitle,
  buildCaptureDesignStudyBrief,
  captureDesignStudyDeepLink,
  createCaptureDesignStudy,
} from "./design-study";

export { createTauriCaptureModuleDefaults } from "./tauri-native";
export type {
  CaptureModuleDefaults,
  CaptureModuleDefaultsOptions,
} from "./tauri-native";
