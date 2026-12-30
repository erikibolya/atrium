import * as React from "react";
import {
  CircleAlert,
  Download,
  ExternalLink,
  FileJson,
  Image as ImageIcon,
  Loader2,
  RefreshCw,
  Send,
  Upload,
  X,
} from "lucide-react";
import {
  MAX_NOTE_LENGTH,
  annotationTimeSpan,
  formatTimecode,
  isUuidV7,
  newUuidV7,
  type Annotation,
} from "@atrium/annotations";
import {
  Badge,
  Button,
  ConfirmDialog,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  IconButton,
  Panel,
  PanelBody,
  PanelFooter,
  PanelHeader,
  Select,
  StatusBar,
  StatusBarItem,
  Textarea,
  cn,
  type StatusTone,
} from "@atrium/ui";
import {
  annotationDisplayName,
  createEditorState,
  selectAnnotation,
  updateAnnotationNote,
  type AnnotationEditorState,
  type CaptureAnnotationColor,
} from "./annotation-state";
import { CaptureDiscussion } from "./CaptureDiscussion";
import { CapturePreviews } from "./CapturePreviews";
import { WorkspaceHeader } from "../WorkspaceHeader";
import { CaptureEditor } from "./CaptureEditor";
import type { VideoNavigation } from "./VideoPreview";
import { CaptureSetup } from "./CaptureSetup";
import { CaptureI18nProvider, useCaptureI18n } from "./i18n";
import type { CaptureMessageKey, CaptureMessageParams } from "./catalog";
import {
  applyDraftEdits,
  defaultIdempotencyKey,
  draftTitle,
  createScreenshotDraft,
} from "./draft";
import { useCaptureRecording } from "./useCaptureRecording";
import { createRecoveryWriter, recoveryKey, recoveryScope, writeRecovery } from "./recovery";
import {
  buildCaptureDesignStudyBrief,
  captureDesignStudyDeepLink,
  defaultCaptureDesignStudyTitle,
  validCaptureStudy,
} from "./design-study";
import {
  CaptureApiError,
  captureErrorLabel,
  designStudyErrorLabel,
  toCaptureApiError,
} from "./errors";
import {
  OfflineBundleLimitError,
  buildOfflineBundle,
  importedCopy,
  importedDraftsFromBundle,
  offlineBundleFilename,
  parseOfflineBundle,
  serializeOfflineBundle,
} from "./offline";
import {
  CaptureQueue,
  captureWaitingReason,
  type CaptureQueueSnapshot,
} from "./queue";
import { usesPortal, usesWindowsVideoPicker } from "./provider";
import { clipboardImageFile, cropFrozenScreen, importScreenshotFile, validateFrozenScreen } from "./screenshot-import";
import type {
  ApprovedDraft,
  CaptureApi,
  CaptureCapabilities,
  CaptureCreateDesignStudy,
  CaptureDesignStudyResult,
  CaptureDesignStudyTarget,
  CaptureDisplaySource,
  CaptureDraftStorage,
  CaptureNavigationLock,
  CaptureLocale,
  CaptureMode,
  CaptureProvider,
  CaptureRuntimeContext,
  CaptureSnapshot,
  CaptureTaskReceipt,
  CaptureTool,
  DesktopCaptureDraft,
  NormalizedRegion,
} from "./types";

const defaultNow = () => new Date();

type NoticeTone = "info" | "success" | "warning" | "danger";

interface CaptureNotice {
  key: CaptureMessageKey;
  params?: CaptureMessageParams;
  tone: NoticeTone;
}

// A replay returns the current study. Its generation may already be finished.
function studyStatus(state: string): CaptureNotice {
  switch (state) {
    case "generating": return { key: "capture.designStudy.generating", tone: "info" };
    case "variants_ready": return { key: "capture.designStudy.ready", tone: "success" };
    case "generation_failed": return { key: "capture.designStudy.failed", tone: "danger" };
    default: return { key: "capture.designStudy.saved", tone: "info" };
  }
}

const NOTICE_CLASSES: Record<NoticeTone, string> = {
  info: "border-info-border bg-info-bg text-info",
  success: "border-success-border bg-success-bg text-success",
  warning: "border-warning-border bg-warning-bg text-warning",
  danger: "border-danger-border bg-danger-bg text-danger",
};

function errorFromStored(draft: DesktopCaptureDraft): CaptureApiError | null {
  if (!draft.last_error) return null;
  return new CaptureApiError({
    code: draft.last_error.code,
    message: draft.last_error.message,
    status: draft.last_error.status,
    retryable: draft.last_error.retryable,
  });
}

function draftStateBadge(
  draft: DesktopCaptureDraft,
  waiting: "auth" | "offline" | null,
): { key: CaptureMessageKey; variant: "neutral" | "info" | "success" | "warning" | "danger" } {
  switch (draft.upload_state) {
    case "uploaded":
      return { key: "capture.draft.uploaded", variant: "success" };
    case "uploading":
      return { key: "capture.draft.uploading", variant: "info" };
    case "failed":
      return { key: "capture.draft.failed", variant: "danger" };
    case "queued":
      if (waiting === "auth") return { key: "capture.draft.waitingAuth", variant: "warning" };
      if (waiting === "offline") return { key: "capture.draft.waitingOffline", variant: "warning" };
      return { key: "capture.draft.queued", variant: "info" };
    default:
      return { key: "capture.draft.local", variant: "neutral" };
  }
}

const AUTH_LABEL_KEYS: Record<string, CaptureMessageKey> = {
  loading: "capture.status.auth.loading",
  authenticated: "capture.status.auth.authenticated",
  signed_out: "capture.status.auth.signed_out",
  offline: "capture.status.auth.offline",
  keyring_unavailable: "capture.status.auth.keyring_unavailable",
  unconfigured: "capture.status.auth.unconfigured",
};

function authTone(status: string): StatusTone {
  if (status === "authenticated") return "success";
  if (status === "loading") return "info";
  if (status === "signed_out" || status === "unconfigured") return "warning";
  return "danger";
}

function connectionLabelKey(connection: string): CaptureMessageKey {
  if (connection === "offline") return "capture.status.offline";
  if (connection === "reconnecting") return "capture.status.reconnecting";
  return "capture.status.online";
}

function connectionTone(connection: string): StatusTone {
  if (connection === "online" || connection === "unknown") return "success";
  if (connection === "reconnecting") return "warning";
  return "danger";
}

function firstTitleLine(text: string | null | undefined): string {
  if (!text) return "";
  const line = text
    .split(/\r?\n/)
    .map((part) => part.trim())
    .find((part) => part.length > 0);
  if (!line) return "";
  const characters = [...line.replace(/\s+/g, " ")];
  return characters.length > 160 ? `${characters.slice(0, 157).join("")}…` : characters.join("");
}

// A replay may run with a different locale or time zone. The server requires
// the original request body, including a title when the capture has no text.
function untitledCapture(draft: DesktopCaptureDraft): string {
  return `Atrium Capture · ${draft.created_at.slice(0, 19).replace("T", " ")} UTC`;
}

function deriveCaptureActionTitle(draft: DesktopCaptureDraft): string {
  const summary = firstTitleLine(draft.summary);
  if (summary) return summary;
  for (const annotation of draft.annotations) {
    const note = firstTitleLine(annotation.note);
    if (note) return note;
  }
  const pageTitle = firstTitleLine(draft.page_title);
  if (pageTitle) return pageTitle;
  return untitledCapture(draft);
}

export interface CaptureModuleProps {
  accountId?: string | null;
  discardRecoveryRef?: React.MutableRefObject<(() => void) | null>;
  provider: CaptureProvider;
  api: CaptureApi;
  storage: CaptureDraftStorage;
  runtime: CaptureRuntimeContext;
  locale?: CaptureLocale;
  now?: () => Date;
  initialDraftId?: string;
  /** Unsaved media, annotations, summary or destination in the active editor. */
  onDirtyChange?: (dirty: boolean) => void;
  /** Keep Capture mounted while waiting for media, saving, or recording. */
  onNavigationLockChange?: (lock: CaptureNavigationLock) => void;
  /** Default true; tests can disable timer-driven retry scheduling. */
  autoFlush?: boolean;
  onOpenTask?: (task: { projectId: string; taskId: string }) => void;
  /**
   * Shell bridge to the Studio auto-start generation API (`POST .../design/studies`).
   * Creates a decoupled design study, never a DesignStudy backing task.
   */
  createDesignStudy?: CaptureCreateDesignStudy;
  /** Opens the Studio study detail deep link created from the capture receipt. */
  onOpenDesignStudy?: (target: CaptureDesignStudyTarget) => void;
  downloadBundle?: (filename: string, json: string) => void;
  /** Reserved for P6-05 pairing/connection status; rendered in the header. */
  connectionSlot?: React.ReactNode;
  /** The surrounding desktop already displays the profile and connection status. */
  shellStatus?: boolean;
  className?: string;
}

export function CaptureModule(props: CaptureModuleProps) {
  // The shell resolves the first project asynchronously. Keep setup and draft
  // controls mounted through that initial load, then reset on project switches.
  const projectId = props.runtime.activeProjectId ?? null;
  const [project, setProject] = React.useState({ id: projectId, generation: 0 });
  if (project.id !== projectId) {
    setProject({ id: projectId, generation: project.generation + (project.id ? 1 : 0) });
  }
  const owner = recoveryScope(props.runtime, props.accountId);
  return (
    <CaptureI18nProvider locale={props.locale ?? "en"}>
      <CaptureModuleInner key={`${owner ?? "unscoped"}:${project.generation}`} {...props} />
    </CaptureI18nProvider>
  );
}

function CaptureModuleInner({
  accountId,
  discardRecoveryRef,
  provider,
  api,
  storage,
  runtime,
  now: nowProp,
  initialDraftId,
  onDirtyChange,
  onNavigationLockChange,
  autoFlush = true,
  onOpenTask,
  createDesignStudy,
  onOpenDesignStudy,
  downloadBundle,
  connectionSlot,
  shellStatus = false,
  className,
}: CaptureModuleProps) {
  const i18n = useCaptureI18n();
  const { t, formatDate } = i18n;
  const now = React.useMemo(() => nowProp ?? defaultNow, [nowProp]);

  // Runtime context ref so the queue always reads the latest shell status without recreation.
  const runtimeRef = React.useRef(runtime);
  runtimeRef.current = runtime;
  const identity = recoveryScope(runtime, accountId);
  const scope = React.useMemo(() => identity ? recoveryKey(identity).catch(() => null) : null, [identity]);
  const [recoveries, setRecoveries] = React.useState<Array<{ draft: DesktopCaptureDraft; revision: string }>>([]);
  const [recoveryError, setRecoveryError] = React.useState(false);
  const writer = React.useMemo(
    () => createRecoveryWriter(storage, () => setRecoveryError(true)),
    [storage],
  );
  React.useLayoutEffect(() => {
    if (discardRecoveryRef) discardRecoveryRef.current = writer.discard;
    window.addEventListener("pagehide", writer.flush);
    return () => {
      if (discardRecoveryRef) discardRecoveryRef.current = null;
      window.removeEventListener("pagehide", writer.flush);
      writer.flush();
    };
  }, [writer, discardRecoveryRef]);

  const queue = React.useMemo(
    () =>
      new CaptureQueue({
        storage,
        api,
        now,
        getContext: () => runtimeRef.current,
        autoSchedule: autoFlush,
        onRecovery: async (draft, revision) => {
          const ownerKey = await scope;
          if (!ownerKey || !draft.idempotency_key.startsWith(`${ownerKey}:`)) return;
          setRecoveries((items) => items.some(item => item.draft.draft_id === draft.draft_id)
            ? items : [...items, { draft, revision }]);
        },
      }),
    [storage, api, now, autoFlush, scope],
  );
  const [queueSnapshot, setQueueSnapshot] = React.useState<CaptureQueueSnapshot>(
    queue.getSnapshot(),
  );
  React.useEffect(() => {
    setQueueSnapshot(queue.getSnapshot());
    const unsubscribe = queue.subscribe(setQueueSnapshot);
    void queue.init();
    return () => {
      unsubscribe();
      queue.dispose();
    };
  }, [queue]);
  React.useEffect(() => {
    void queue.onContextChanged();
  }, [queue, runtime.authStatus, runtime.connection]);

  // Provider capabilities/sources.
  const [capabilities, setCapabilities] = React.useState<CaptureCapabilities | null>(null);
  const [capabilitiesLoading, setCapabilitiesLoading] = React.useState(true);
  const [capabilitiesError, setCapabilitiesError] = React.useState<unknown>(null);
  const [sources, setSources] = React.useState<CaptureDisplaySource[]>([]);
  const [sourcesLoading, setSourcesLoading] = React.useState(false);
  const [sourcesError, setSourcesError] = React.useState<unknown>(null);
  const loadSeqRef = React.useRef(0);

  const loadSources = React.useCallback(async () => {
    const seq = ++loadSeqRef.current;
    setCapabilities(null);
    setCapabilitiesLoading(true);
    setCapabilitiesError(null);
    setSources([]);
    setSourcesLoading(false);
    setSourcesError(null);
    setCaptureError(null);
    try {
      const caps = await provider.capabilities();
      if (seq !== loadSeqRef.current) return;
      setCapabilities(caps);
      setCapabilitiesLoading(false);
      if (caps.screenshots || (caps.video.available && !usesWindowsVideoPicker(caps))) {
        setMode((current) =>
          usesPortal(caps) && !caps.regions && caps.windows ? "window" :
          (current === "window" && !caps.windows) ||
          (current === "region" && (!caps.screenshots || !caps.regions)) ? "screen" : current
        );
        setSourcesLoading(true);
        try {
          const list = await provider.listSources();
          if (seq !== loadSeqRef.current) return;
          setSources(Array.isArray(list) ? list : []);
        } catch (error) {
          if (seq !== loadSeqRef.current) return;
          setSourcesError(toCaptureApiError(error));
          setSources([]);
        } finally {
          if (seq === loadSeqRef.current) setSourcesLoading(false);
        }
      } else {
        setSources([]);
        setSourcesLoading(false);
      }
    } catch (error) {
      if (seq !== loadSeqRef.current) return;
      setCapabilitiesError(toCaptureApiError(error));
      setCapabilities(null);
      setCapabilitiesLoading(false);
      setSourcesLoading(false);
    }
  }, [provider]);

  React.useLayoutEffect(() => {
    void loadSources();
    return () => {
      loadSeqRef.current += 1;
    };
  }, [loadSources]);

  const [mode, setMode] = React.useState<CaptureMode>("screen");
  const [selectedSourceId, setSelectedSourceId] = React.useState<string | null>(null);
  const [region, setRegion] = React.useState<NormalizedRegion | null>(null);
  const [frozenScreen, setFrozenScreen] = React.useState<CaptureSnapshot | null>(null);
  const [regionError, setRegionError] = React.useState(false);
  const clearPreview = React.useCallback(() => {
    setFrozenScreen(null);
    setRegion(null);
    setRegionError(false);
  }, []);

  const wantedKind: "screen" | "window" = mode === "window" ? "window" : "screen";
  const modeSources = React.useMemo(
    () => sources.filter((source) => source.kind === wantedKind),
    [sources, wantedKind],
  );
  React.useEffect(() => {
    if (selectedSourceId && modeSources.some((source) => source.id === selectedSourceId)) return;
    const next =
      modeSources.find((source) => source.primary) ?? modeSources[0] ?? null;
    setSelectedSourceId(next ? next.id : null);
  }, [modeSources, selectedSourceId]);
  const selectedSource =
    modeSources.find((source) => source.id === selectedSourceId) ?? null;
  React.useLayoutEffect(clearPreview, [mode, selectedSource, clearPreview]);

  // Capture / video state.
  const [captureBusy, setCaptureBusy] = React.useState(false);
  const [captureError, setCaptureError] = React.useState<unknown>(null);
  const [importBusy, setImportBusy] = React.useState(false);
  const [importError, setImportError] = React.useState<unknown>(null);
  const [videoConsent, setVideoConsent] = React.useState(false);
  const pageGeneration = React.useRef(0);
  React.useLayoutEffect(() => {
    const hide = () => {
      // Invalidate pending portal replies and crops without interrupting source enumeration.
      pageGeneration.current++;
      setVideoConsent(false);
      if (usesPortal(capabilities)) clearPreview();
    };
    window.addEventListener("pagehide", hide);
    return () => window.removeEventListener("pagehide", hide);
  }, [capabilities, clearPreview]);
  const windowsPicker = usesWindowsVideoPicker(capabilities);
  // Late GDI enumeration must not reset consent or dismiss a picker error.
  const videoSource = windowsPicker ? "windows:picker" : selectedSource;
  const videoMode = windowsPicker ? "screen" : mode;
  const video = useCaptureRecording(now, () => void handleStopVideo());
  const setupBusy = video.locked || captureBusy || importBusy;
  React.useEffect(() => {
    if (!frozenScreen || setupBusy) return;
    const discard = (event: KeyboardEvent) => {
      if (event.key === "Escape") clearPreview();
    };
    window.addEventListener("keydown", discard);
    return () => window.removeEventListener("keydown", discard);
  }, [clearPreview, frozenScreen, setupBusy]);
  React.useEffect(() => {
    setCaptureError(null);
  }, [mode, selectedSource, provider]);
  React.useEffect(() => {
    setVideoConsent(false);
    video.clearError();
  }, [videoMode, videoSource, provider]);

  // Working draft / editor state.
  const [workingDraft, setWorkingDraft] = React.useState<DesktopCaptureDraft | null>(null);
  const [editorSession, setEditorSession] = React.useState(0);
  const viewportRef = React.useRef<HTMLDivElement>(null);
  React.useLayoutEffect(() => {
    viewportRef.current?.scrollIntoView?.({ block: "nearest" });
  }, [editorSession]);
  const [player, setPlayer] = React.useState<VideoNavigation | null>(null);
  const waitingForVideo = workingDraft?.kind === "video" && !player;
  const [unsavedMedia, setUnsavedMedia] = React.useState(false);
  const [editorState, setEditorState] = React.useState<AnnotationEditorState>(() =>
    createEditorState(),
  );
  const [summary, setSummary] = React.useState("");
  const [tool, setTool] = React.useState<CaptureTool>("select");
  const [colorKey, setColorKey] = React.useState<CaptureAnnotationColor["key"]>("red");
  const [zoom, setZoom] = React.useState(1);
  const [pendingReplacement, setPendingReplacement] = React.useState<(() => void) | null>(null);
  const [baselineProjectId, setBaselineProjectId] = React.useState<string | null>(null);
  const [selectedProjectId, setSelectedProjectId] = React.useState<string | null>(() => {
    const active = runtime.activeProjectId;
    if (active && runtime.projects.some((project) => project.id === active)) return active;
    return null;
  });
  const [notice, setNotice] = React.useState<CaptureNotice | null>(null);
  const [saveBusy, setSaveBusy] = React.useState(false);
  const mediaBusy = setupBusy || saveBusy;
  const navigationLock = video.locked ? "recording" : mediaBusy ? "media" : null;
  React.useLayoutEffect(() => {
    onNavigationLockChange?.(navigationLock);
    return () => onNavigationLockChange?.(null);
  }, [navigationLock, onNavigationLockChange]);
  const [saveError, setSaveError] = React.useState<unknown>(null);
  const [deleteTargetId, setDeleteTargetId] = React.useState<string | null>(null);
  const [recovered, setRecovered] = React.useState(false);
  const dirty = workingDraft !== null && (
    recovered ||
    summary !== workingDraft.summary ||
    selectedProjectId !== baselineProjectId ||
    editorState.annotations.length !== workingDraft.annotations.length ||
    editorState.annotations.some((item, index) => {
      const original = workingDraft.annotations[index];
      return item !== original && JSON.stringify(item) !== JSON.stringify(original);
    })
  );
  React.useLayoutEffect(() => {
    if (!scope) return;
    if (!dirty || !workingDraft) {
      writer.discard();
      return;
    }
    writer.schedule(scope, runtime.activeProjectId ?? null, workingDraft, {
      annotations: editorState.annotations, summary, project_id: selectedProjectId,
    }, now());
  }, [scope, writer, dirty, workingDraft, editorState.annotations, summary, selectedProjectId, now, runtime.activeProjectId]);
  // An untouched image is still the only copy in Capture. Guard it without
  // writing private media into recovery storage until there are actual edits.
  const unsaved = dirty || unsavedMedia;
  const dirtyRef = React.useRef(unsaved);
  React.useLayoutEffect(() => {
    dirtyRef.current = unsaved;
    onDirtyChange?.(unsaved);
  }, [unsaved, onDirtyChange]);
  const requestReplacement = React.useCallback((replace: () => void) => {
    if (dirtyRef.current) setPendingReplacement(() => replace);
    else replace();
  }, []);

  // One-step "Create task" / "Create design study" actions.
  const [actionBusy, setActionBusy] = React.useState<"task" | "design_study" | "chat" | null>(null);
  const [actionError, setActionError] = React.useState<unknown>(null);
  const [actionResult, setActionResult] = React.useState<
    | { kind: "task"; receipt: CaptureTaskReceipt; projectId: string }
    | { kind: "design_study"; study: CaptureDesignStudyResult }
    | null
  >(null);
  const activeDesignStudy = actionResult?.kind === "design_study" ? actionResult.study : null;
  const studyBadge = activeDesignStudy && studyStatus(activeDesignStudy.state);
  const [studyError, setStudyError] = React.useState(false);
  const studyExpired = studyError && actionError instanceof CaptureApiError && actionError.code === "study_replay_expired";
  const waitingForStudySave = workingDraft && !dirty && queue.errorFor(workingDraft.draft_id)?.code.startsWith("draft_study_");
  const actionVersion = React.useRef(0);
  React.useLayoutEffect(() => () => { ++actionVersion.current; }, []);
  const invalidateAction = React.useCallback(() => {
    ++actionVersion.current;
    setActionBusy(null);
    setActionError(null);
    setActionResult(null);
    setStudyError(false);
  }, []);

  // Offline bundle dialog.
  const [bundleDialog, setBundleDialog] = React.useState<{
    mode: "export" | "import";
    json: string;
  } | null>(null);
  const [bundleImportText, setBundleImportText] = React.useState("");
  const [bundleError, setBundleError] = React.useState<unknown>(null);

  const storedDraft = workingDraft
    ? queueSnapshot.drafts.find((draft) => draft.draft_id === workingDraft.draft_id) ?? null
    : null;
  const statusDraft = storedDraft ?? workingDraft;
  const [chatId, setChatId] = React.useState<string | null>(null);
  const [approval, setApproval] = React.useState<ApprovedDraft | null>(null);
  const chatOpen = chatId && !dirty && statusDraft?.project_id === selectedProjectId && statusDraft?.receipt?.capture_id === chatId;
  React.useEffect(() => {
    if (!chatOpen) { setChatId(null); setApproval(null); }
  }, [chatOpen]);
  const waiting = captureWaitingReason(runtime);
  const queuedCount = queueSnapshot.drafts.filter((draft) => draft.upload_state === "queued").length;
  const failedCount = queueSnapshot.drafts.filter((draft) => draft.upload_state === "failed").length;
  const draftCount = queueSnapshot.drafts.length;

  const openDraftInEditor = React.useCallback(
    (draft: DesktopCaptureDraft, restored: boolean) => {
      clearPreview();
      // Reopening, even under the same ID, releases the old player and drag.
      // Ordinary saves and copies retain the current paused frame.
      setEditorSession(session => session + 1);
      setRecovered(false);
      setUnsavedMedia(!restored);
      setVideoConsent(false);
      setWorkingDraft(draft);
      setEditorState(createEditorState(draft.annotations));
      setSummary(draft.summary);
      const projectId =
        draft.project_id ??
          (runtimeRef.current.activeProjectId &&
          runtimeRef.current.projects.some((p) => p.id === runtimeRef.current.activeProjectId)
            ? runtimeRef.current.activeProjectId
            : null);
      setSelectedProjectId(projectId);
      setBaselineProjectId(projectId);
      setTool("select");
      setZoom(1);
      setNotice(null);
      setImportError(null);
      setSaveError(null);
      invalidateAction();
    },
    [clearPreview, invalidateAction],
  );

  const initialRestoredRef = React.useRef(false);
  React.useEffect(() => {
    if (initialRestoredRef.current || !queueSnapshot.loaded) return;
    if (!initialDraftId) return;
    if (setupBusy || workingDraft) {
      initialRestoredRef.current = true;
      return;
    }
    const found = queueSnapshot.drafts.find((draft) => draft.draft_id === initialDraftId);
    if (found) {
      initialRestoredRef.current = true;
      openDraftInEditor(found, true);
    }
  }, [initialDraftId, openDraftInEditor, queueSnapshot.drafts, queueSnapshot.loaded, setupBusy, workingDraft]);

  const startNewCapture = () => {
    setRecovered(false);
    setUnsavedMedia(false);
    setWorkingDraft(null);
    setEditorState(createEditorState());
    setSummary("");
    setTool("select");
    setZoom(1);
    setSaveError(null);
    invalidateAction();
    setNotice(null);
    setCaptureError(null);
    setImportError(null);
    video.clearError();
  };

  const handleCapture = async () => {
    if (mediaBusy || capabilitiesLoading || sourcesLoading) return;
    setCaptureError(null);
    if (!capabilities || !capabilities.screenshots) {
      setCaptureError(
        new CaptureApiError({
          code: "capture_backend_unavailable",
          message: "Screen capture is unavailable on this build.",
        }),
      );
      return;
    }
    if (!selectedSource) {
      setCaptureError(
        new CaptureApiError({
          code: "source_required",
          message: "Select a source first.",
        }),
      );
      return;
    }
    const portalRegion = mode === "region" && usesPortal(capabilities);
    if (mode === "region" && !region && !(portalRegion && !frozenScreen)) {
      setRegionError(true);
      return;
    }
    setCaptureBusy(true);
    const sourceGeneration = loadSeqRef.current;
    const page = pageGeneration.current;
    const current = () => sourceGeneration === loadSeqRef.current && page === pageGeneration.current;
    try {
      if (portalRegion && !frozenScreen) {
        const frame = await provider.captureSnapshot({ mode: "screen", source_id: selectedSource.id });
        if (!current()) return;
        validateFrozenScreen(frame);
        if (frame.source_id !== selectedSource.id) {
          throw new CaptureApiError({ code: "invalid_source", message: "Capture source changed." });
        }
        setFrozenScreen(frame);
        return;
      }
      const snapshot = portalRegion && frozenScreen && region
        ? await cropFrozenScreen(frozenScreen, region)
        : await provider.captureSnapshot({
            mode, source_id: selectedSource.id, ...(mode === "region" ? { region } : {}),
          });
      if (!current()) return;
      if (snapshot.mode !== mode || snapshot.source_id !== selectedSource.id) {
        throw new CaptureApiError({ code: "invalid_source", message: "Capture source changed." });
      }
      const draft = createScreenshotDraft(snapshot, {
        now: now(),
        projectId:
          selectedProjectId ??
          (runtime.activeProjectId && isUuidV7(runtime.activeProjectId)
            ? runtime.activeProjectId
            : null),
        taskId: null,
      });
      openDraftInEditor(draft, false);
    } catch (error) {
      if (current()) setCaptureError(toCaptureApiError(error));
    } finally {
      setCaptureBusy(false);
    }
  };

  const handleImportFile = React.useCallback(
    async (file: File, filename?: string) => {
      if (mediaBusy) return;
      setImportBusy(true);
      setImportError(null);
      try {
        const snapshot = await importScreenshotFile(file, {
          now: now(),
          filename: filename ?? (file.name || undefined),
        });
        const draft = createScreenshotDraft(snapshot, {
          now: now(),
          projectId:
            selectedProjectId ??
            (runtimeRef.current.activeProjectId &&
            isUuidV7(runtimeRef.current.activeProjectId)
              ? runtimeRef.current.activeProjectId
              : null),
          taskId: null,
        });
        requestReplacement(() => {
          openDraftInEditor(draft, false);
          setNotice({ key: "capture.import.success", tone: "success" });
        });
      } catch (error) {
        setImportError(error);
      } finally {
        setImportBusy(false);
      }
    },
    [mediaBusy, now, openDraftInEditor, requestReplacement, selectedProjectId],
  );

  // The paste listener must reflect the editor and its locks on the first
  // painted frame, including the frame that replaces the import setup.
  React.useLayoutEffect(() => {
    if (typeof window === "undefined") return undefined;
    const handlePaste = (event: ClipboardEvent) => {
      if (setupBusy || bundleDialog || deleteTargetId || pendingReplacement || saveBusy || actionBusy) return;
      const file = clipboardImageFile(event.clipboardData);
      if (!file) return;
      event.preventDefault();
      const rawName = file.name.trim();
      const filename =
        rawName && rawName.toLowerCase() !== "image.png"
          ? rawName
          : t("capture.import.pastedName");
      void handleImportFile(file, filename);
    };
    window.addEventListener("paste", handlePaste);
    return () => window.removeEventListener("paste", handlePaste);
  }, [actionBusy, bundleDialog, deleteTargetId, handleImportFile, setupBusy, pendingReplacement, saveBusy, t]);

  const handleStartVideo = async () => {
    if (mediaBusy || !videoConsent || !videoSource || videoMode === "region" ||
      !capabilities?.video.available || capabilitiesLoading || (!windowsPicker && sourcesLoading)) return;
    const source = videoSource === "windows:picker"
      ? { kind: "screen" as const, id: videoSource, title: t("capture.windows.recording") }
      : videoSource;
    setVideoConsent(false);
    await video.start(provider, source, selectedProjectId, capabilities.video.max_duration_ms);
  };

  const handleStopVideo = async () => {
    const draft = await video.finish(true);
    if (draft) {
      openDraftInEditor(draft, false);
      setNotice({ key: "capture.video.finished", tone: "success" });
    }
  };

  // While the local write runs, the editor stays editable but cannot be
  // replaced. Even if typing withdraws a send, the saved copy is now the
  // baseline. Never overwrite newer text, selection or destination with it.
  const acceptSavedBase = React.useCallback((saved: DesktopCaptureDraft) => {
    setRecovered(false);
    setUnsavedMedia(false);
    setWorkingDraft(saved);
    setBaselineProjectId(saved.project_id);
  }, []);

  const persistCurrentDraft = React.useCallback(
    async (surface: "save" | "action" | "copy" = "save", version = actionVersion.current): Promise<DesktopCaptureDraft | null> => {
      if (!workingDraft) return null;
      const reportError = (error: unknown) => {
        const typed = toCaptureApiError(error);
        if (surface === "action") setActionError(typed);
        else setSaveError(typed);
      };
      if (selectedProjectId !== null && !isUuidV7(selectedProjectId)) {
        reportError(
          new CaptureApiError({
            code: "validation_failed",
            message: "Project ID must be a canonical UUIDv7.",
          }),
        );
        return null;
      }
      const patch = {
        annotations: editorState.annotations,
        summary,
        project_id: selectedProjectId,
      };
      const existing = queue.getSnapshot().drafts.find(
        (draft) => draft.draft_id === workingDraft.draft_id,
      );
      try {
        let result: { draft: DesktopCaptureDraft; forked: boolean };
        if (surface === "copy") {
          const draft_id = newUuidV7(now().getTime());
          const edited = applyDraftEdits(workingDraft, patch, now()).draft;
          const draft = await queue.saveLocal({
            ...edited, draft_id, created_at: now().toISOString(), idempotency_key: defaultIdempotencyKey(draft_id),
          });
          result = { draft, forked: true };
          await queue.reloadDraft(workingDraft.draft_id).catch(() => undefined);
        } else if (existing) {
          if (!dirty && !unsavedMedia) {
            const error = queue.errorFor(existing.draft_id);
            if (error) throw error;
            return existing;
          }
          result = await queue.editDraft(existing.draft_id, patch);
        } else {
          const edited = applyDraftEdits(workingDraft, patch, now());
          result = { draft: await queue.saveLocal(edited.draft), forked: false };
        }
        acceptSavedBase(result.draft);
        if (version !== actionVersion.current) return null;
        setEditorState(createEditorState(result.draft.annotations));
        setSummary(result.draft.summary);
        if (result.forked) {
          setNotice({ key: "capture.submit.editForked", tone: "info" });
          setActionResult(null);
          setActionError(null);
        }
        return result.draft;
      } catch (error) {
        if (version === actionVersion.current) reportError(error);
        return null;
      }
    },
    [
      acceptSavedBase,
      dirty,
      unsavedMedia,
      editorState.annotations,
      now,
      queue,
      selectedProjectId,
      summary,
      workingDraft,
    ],
  );

  const handleSaveDraft = async (copy = false) => {
    if (mediaBusy || actionBusy) return;
    setSaveBusy(true);
    setSaveError(null);
    setNotice(null);
    try {
      if (!workingDraft) return;
      const saved = await persistCurrentDraft(copy ? "copy" : "save");
      if (saved && !copy) {
        setNotice({ key: "capture.draft.saved", tone: "success" });
      }
    } finally {
      setSaveBusy(false);
    }
  };

  const handleCreateFromCapture = async (action: "task" | "design_study" | "chat", replaceExpired = false) => {
    if (!workingDraft || mediaBusy || actionBusy || waitingForVideo) return;
    if (action === "design_study" && (waitingForStudySave || studyExpired !== replaceExpired)) return;
    setStudyError(false);
    setActionError(null);
    setActionResult(null);
    setNotice(null);
    if (!selectedProjectId || !isUuidV7(selectedProjectId)) {
      setActionError(
        new CaptureApiError({
          code: "project_required",
          message: "Select a project before uploading.",
        }),
      );
      return;
    }
    const waitingReason = captureWaitingReason(runtimeRef.current);
    if (waitingReason === "auth") {
      setActionError(
        new CaptureApiError({
          code: "auth_required",
          message: "Sign in to create tasks.",
          status: null,
          retryable: false,
        }),
      );
      return;
    }
    const version = ++actionVersion.current;
    const current = () => version === actionVersion.current;
    setActionBusy(action);
    let taskRequested = false;
    try {
      setSaveBusy(true);
      let draft = await persistCurrentDraft("action", version).finally(() => setSaveBusy(false));
      if (!draft || !current()) return;
      if (waitingReason === "offline" || captureWaitingReason(runtimeRef.current) !== null) {
        throw new CaptureApiError({ code: "network_error", message: "The server is unreachable." });
      }
      if (draft.upload_state !== "uploaded" || !draft.receipt) {
        const queued = await queue.enqueue({
          ...draft,
          project_id: selectedProjectId,
          task_id: null,
        }, current);
        if (!current()) return;
        await queue.flush();
        if (!current()) return;
        const storageError = queue.errorFor(queued.draft_id);
        if (storageError) throw storageError;
        const latest =
          queue.getSnapshot().drafts.find((item) => item.draft_id === queued.draft_id) ??
          queued;
        setWorkingDraft(latest);
        draft = latest;
        if (draft.upload_state !== "uploaded" || !draft.receipt) {
          if (draft.last_error) {
            throw new CaptureApiError({
              code: draft.last_error.code,
              message: draft.last_error.message,
              status: draft.last_error.status,
              retryable: draft.last_error.retryable,
            });
          }
          throw new CaptureApiError({
            code: draft.upload_state === "failed" ? "upload_failed" : "network_error",
            message: "Capture upload did not complete.",
            status: null,
            retryable: draft.upload_state === "queued",
          });
        }
      }
      const captureId = draft.receipt!.capture_id;
      if (action === "chat") { setChatId(captureId); return; }
      if (action === "design_study") {
        const startStudy = createDesignStudy ?? api.createDesignStudy;
        if (!startStudy) throw new CaptureApiError({
          code: "design_study_unavailable", message: "Studio unavailable.",
        });
        const title = defaultCaptureDesignStudyTitle(draft) || untitledCapture(draft);
        try {
          const request = {
            kind: draft.kind,
            project_id: selectedProjectId,
            capture_id: captureId,
            round_id: draft.receipt!.round_id,
            title,
            // The server resolves screenshot notes from the authorized receipt.
            brief: buildCaptureDesignStudyBrief(draft.kind === "screenshot"
              ? { ...draft, annotations: [] }
              : draft),
          };
          const attempt = await queue.beginStudy(draft, replaceExpired);
          if (!current()) return;
          if (captureWaitingReason(runtimeRef.current) !== null) {
            throw new CaptureApiError({ code: "network_error", message: "The server is unreachable." });
          }
          const study = await startStudy({ ...request, idempotency_key: `desktop-design_study:${attempt.request_id}` });
          if (!current()) return;
          if (!validCaptureStudy(study, selectedProjectId)) {
            throw new CaptureApiError({ code: "invalid_server_response", message: "Invalid study." });
          }
          await queue.confirmStudy(draft.draft_id, attempt);
          if (!current()) return;
          setActionResult({ kind: action, study: {
            ...study,
            deep_link: captureDesignStudyDeepLink(selectedProjectId, study.study_id),
          } });
          setNotice(study.state === "generating"
            ? { key: "capture.designStudy.created", tone: "success" }
            : studyStatus(study.state));
        } catch (error) {
          if (current()) setStudyError(true);
          throw error;
        }
        return;
      }
      taskRequested = true;
      const result = await api.createTaskFromCapture({
        project_id: selectedProjectId,
        capture_id: captureId,
        // The persisted receipt survives closing the window after a lost reply.
        // A changed request under the same key is rejected by the server.
        idempotency_key: `desktop-task:${captureId}`,
        request: {
          title: deriveCaptureActionTitle(draft),
          kind: "implementation",
          role_key: "orchestrator",
          ...(chatOpen && approval && captureId === chatId ? { approved_draft: approval } : {}),
          queue: true,
        },
      });
      if (!current()) return;
      setActionResult({ kind: action, receipt: result, projectId: selectedProjectId });
      setNotice({
        key: result.held ? "capture.actions.createTaskHeld" : "capture.actions.createTaskQueued",
        tone: "success",
      });
    } catch (error) {
      const failure = toCaptureApiError(error);
      if (current()) setActionError(taskRequested && failure.code === "idempotency_conflict"
        ? new CaptureApiError({ code: "task_already_requested", message: "Check the project for an existing task." })
        : failure);
    } finally {
      if (current()) setActionBusy(null);
    }
  };

  const handleEditorMutation = React.useCallback(
    (nextState: AnnotationEditorState, nextSummary: string) => {
      setEditorState(nextState);
      setSummary(nextSummary);
      if (!workingDraft || (nextState.annotations === editorState.annotations && nextSummary === summary)) return;
      invalidateAction();
      // React can still be showing the local badge while native storage is
      // already reserving the upload. Cancel against the queue's current state.
      const existing = queue.getSnapshot().drafts.find(
        (draft) => draft.draft_id === workingDraft.draft_id,
      );
      if (!existing) return;
      if (existing.upload_state === "uploaded") {
        // An automatic fork in the regular list would expose unsaved changes
        // outside this identity. Scoped editors fork on explicit save instead.
        if (scope || mediaBusy) return;
        const version = actionVersion.current;
        setSaveBusy(true);
        void (async () => {
          try {
            const result = await queue.editDraft(existing.draft_id, {
              annotations: nextState.annotations,
              summary: nextSummary,
              project_id: selectedProjectId,
            });
            acceptSavedBase(result.draft);
            if (version === actionVersion.current && result.forked) {
              setNotice({ key: "capture.submit.editForked", tone: "info" });
            }
          } catch (error) {
            if (version === actionVersion.current) setActionError(toCaptureApiError(error));
          } finally {
            setSaveBusy(false);
          }
        })();
      } else if (existing.upload_state === "queued" || existing.upload_state === "uploading") {
        void queue.cancel(existing.draft_id).catch(setSaveError);
      }
    },
    [acceptSavedBase, editorState.annotations, invalidateAction, mediaBusy, queue, scope, selectedProjectId, summary, workingDraft],
  );

  const handleAnnotationNoteChange = (annotationId: string, note: string) => {
    try {
      const next = updateAnnotationNote(editorState, annotationId, note);
      handleEditorMutation(next, summary);
    } catch (error) {
      setActionError(toCaptureApiError(error));
    }
  };

  const handleSelectAnnotation = (annotation: Annotation) => {
    const span = annotationTimeSpan(annotation);
    if (span && !player?.seek(span.startMs)) return;
    setEditorState(selectAnnotation(editorState, annotation.id));
    viewportRef.current?.scrollIntoView?.({ block: "nearest" });
  };

  const restoreDraft = async (id: string) => {
    invalidateAction();
    const version = actionVersion.current;
    const current = () => version === actionVersion.current;
    setSaveBusy(true);
    setNotice(null);
    try {
      const latest = await queue.reloadDraft(id, current);
      if (!current()) return;
      if (latest) openDraftInEditor(latest, true);
      else {
        if (workingDraft?.draft_id === id) setUnsavedMedia(true);
        setNotice({ key: "capture.error.draftRemoved", tone: "danger" });
      }
    } catch {
      // The queue shows the storage error. Only replace after a successful read.
    } finally {
      setSaveBusy(false);
    }
  };

  const handleDeleteDraftConfirm = async () => {
    const target = deleteTargetId;
    setDeleteTargetId(null);
    if (!target) return;
    setSaveBusy(true);
    setNotice(null);
    if (workingDraft?.draft_id === target) invalidateAction();
    const version = actionVersion.current;
    try {
      await queue.deleteDraft(target);
      if (workingDraft?.draft_id === target) {
        if (version === actionVersion.current) startNewCapture();
        else {
          // Edits made after confirmation belong to a fresh, unsaved copy.
          // Leave text, selection, destination and recovery protection intact.
          const copy = importedCopy(workingDraft, now());
          setWorkingDraft(copy);
          setUnsavedMedia(true);
        }
      }
    } catch {
      // The list shows the storage error. Keep this editor and its recovery copy.
    } finally {
      setSaveBusy(false);
    }
  };

  const handleProjectChange = (value: string) => {
    setSelectedProjectId(value === "" ? null : value);
    invalidateAction();
    setNotice(null);
    if (workingDraft) {
      const existing = queue.getSnapshot().drafts.find(
        (draft) => draft.draft_id === workingDraft.draft_id,
      );
      if (existing && ["queued", "uploading", "failed"].includes(existing.upload_state)) {
        void queue.cancel(existing.draft_id).catch(setSaveError);
      }
    }
  };

  const openExportDialog = () => {
    setBundleError(null);
    if (queueSnapshot.drafts.length === 0) {
      setNotice({ key: "capture.offline.exportEmpty", tone: "warning" });
      return;
    }
    try {
      const bundle = buildOfflineBundle(queueSnapshot.drafts, { now: now() });
      const json = serializeOfflineBundle(bundle);
      setBundleImportText("");
      setBundleDialog({ mode: "export", json });
    } catch (error) {
      setNotice({
        key: error instanceof OfflineBundleLimitError ? "capture.offline.exportLimit" : "capture.offline.exportFailed",
        tone: "danger",
      });
    }
  };

  const openImportDialog = () => {
    setBundleError(null);
    setBundleImportText("");
    setBundleDialog({ mode: "import", json: "" });
  };

  const handleImportBundle = async () => {
    if (saveBusy) return;
    setBundleError(null);
    setNotice(null);
    let imported: DesktopCaptureDraft[];
    try {
      const bundle = parseOfflineBundle(bundleImportText);
      imported = importedDraftsFromBundle(bundle, now());
    } catch {
      setBundleError(new CaptureApiError({ code: "offline_bundle_invalid", message: "Invalid bundle." }));
      return;
    }
    setSaveBusy(true);
    try {
      await queue.upsertMany(imported);
      setBundleDialog(null);
      setNotice({
        key: "capture.offline.imported",
        params: { count: imported.length },
        tone: "success",
      });
    } catch (error) {
      setBundleError(toCaptureApiError(error));
    } finally {
      setSaveBusy(false);
    }
  };

  const handleDownloadBundle = () => {
    if (!bundleDialog || bundleDialog.mode !== "export") return;
    const filename = offlineBundleFilename(now());
    if (downloadBundle) {
      downloadBundle(filename, bundleDialog.json);
      return;
    }
    if (
      typeof document !== "undefined" &&
      typeof URL !== "undefined" &&
      typeof URL.createObjectURL === "function"
    ) {
      const blob = new Blob([bundleDialog.json], { type: "application/json" });
      const url = URL.createObjectURL(blob);
      const anchor = document.createElement("a");
      anchor.href = url;
      anchor.download = filename;
      anchor.click();
      setTimeout(() => URL.revokeObjectURL(url), 0);
    }
  };

  const selectedAnnotations = editorState.annotations;
  const statusBadge = statusDraft
    ? draftStateBadge(statusDraft, waiting)
    : null;
  const statusError = statusDraft ? errorFromStored(statusDraft) : null;

  return (
    <div
      data-testid="capture-module"
      data-update-pending={Boolean(unsaved || (workingDraft && !storedDraft) || setupBusy ||
        actionBusy || saveBusy || queueSnapshot.storageError ||
        queueSnapshot.drafts.some(draft => draft.upload_state === "uploading"))}
      className={cn(
        "flex h-full min-h-0 min-w-0 flex-col bg-window text-primary",
        className,
      )}
    >
      <WorkspaceHeader
        workspace="capture"
        icon={ImageIcon}
        heading={t("capture.title")}
        description={t("capture.subtitle")}
        actions={!video.locked && connectionSlot}
      />

      {runtime.connection !== "online" && runtime.connection !== "unknown" ? (
        <div
          role="status"
          data-testid="capture-offline-banner"
          className="flex shrink-0 items-center gap-2 border-b border-warning-border bg-warning-bg px-2.5 py-1 text-xs text-warning"
        >
          <CircleAlert className="size-3.5 shrink-0" aria-hidden="true" />
          {t("capture.status.offlineBanner")}
        </div>
      ) : null}
      {runtime.authStatus !== "authenticated" && runtime.authStatus !== "loading" ? (
        <div
          role="status"
          data-testid="capture-auth-banner"
          className="flex shrink-0 items-center gap-2 border-b border-info-border bg-info-bg px-2.5 py-1 text-xs text-info"
        >
          <CircleAlert className="size-3.5 shrink-0" aria-hidden="true" />
          {t("capture.status.authBanner")}
        </div>
      ) : null}
      {notice ? (
        <div
          role={notice.tone === "danger" ? "alert" : "status"}
          data-testid="capture-notice"
          className={cn(
            "shrink-0 border-b px-2.5 py-1 text-xs",
            NOTICE_CLASSES[notice.tone],
          )}
        >
          {t(notice.key, notice.params)}
        </div>
      ) : null}

      <div className={cn(
        "grid min-h-0 min-w-0 flex-1 grid-cols-1 overflow-y-auto",
        // In the scrolling layout, let the editor grow around the preview when
        // shortcuts wrap or the user resizes the summary. Notes scroll separately.
        workingDraft
          ? "grid-rows-[minmax(min-content,1fr)_max-content_auto] md:grid-cols-[minmax(0,1fr)_17rem] md:grid-rows-[minmax(min-content,1fr)_auto] lg:grid-cols-[16rem_minmax(0,1fr)_18rem] lg:grid-rows-[minmax(0,1fr)]"
          : "grid-rows-[minmax(24rem,1fr)_auto] md:grid-cols-[16rem_minmax(0,1fr)] md:grid-rows-[minmax(0,1fr)]",
      )}>
        <Panel
          className={cn(
            "border-subtle",
            workingDraft
              ? "max-lg:order-last max-lg:col-span-full max-lg:h-52 max-lg:border-t lg:border-r"
              : "max-md:order-last max-md:h-52 max-md:border-t md:border-r",
          )}
          data-testid="capture-drafts-panel"
        >
          <PanelHeader
            title={t("capture.draft.title")}
            className="h-10 px-3"
            actions={workingDraft &&
              <Button variant="secondary" size="xs" disabled={mediaBusy} onClick={() => requestReplacement(startNewCapture)}>
                {t("capture.draft.new")}
              </Button>
            }
          />
          {draftCount > 0 && (
            <div className="flex flex-wrap gap-2 border-b border-subtle px-3 py-1.5 text-xs text-secondary" role="status">
              <span data-testid="capture-header-drafts">
                {t(draftCount === 1 ? "capture.status.draft" : "capture.status.drafts", {
                  count: i18n.formatNumber(draftCount),
                })}
              </span>
              <span data-testid="capture-header-queue" className={cn(failedCount > 0 && "text-warning")}>
                {t("capture.status.queue", {
                  queued: i18n.formatNumber(queuedCount),
                  failed: i18n.formatNumber(failedCount),
                })}
              </span>
            </div>
          )}
          <PanelBody className="space-y-2 p-1.5">
            {recoveryError && <p role="alert" className="text-xs text-danger">{t("capture.recovery.error")}</p>}
            {queueSnapshot.loaded && recoveries.map(({ draft: copy, revision }) => {
              if (!copy.idempotency_key.endsWith(`:${runtime.activeProjectId ?? ""}`)) return null;
              if (runtime.activeProjectId && !runtime.projects.some(p => p.id === runtime.activeProjectId)) return null;
              if (copy.project_id && !runtime.projects.some(p => p.id === copy.project_id)) return null;
              const remove = () => setRecoveries(items => items.filter(item => item.draft !== copy));
              return (
                <section key={copy.draft_id} className="space-y-1 rounded-sm border border-warning-border bg-warning-bg p-2 text-xs">
                  <p>{t("capture.recovery.found", { when: formatDate(copy.updated_at) })}</p>
                  <div className="flex flex-wrap gap-1">
                    <Button size="xs" disabled={mediaBusy} onClick={() => requestReplacement(() => {
                      initialRestoredRef.current = true;
                      const id = newUuidV7(now().getTime());
                      writer.resume(copy.draft_id, revision);
                      openDraftInEditor({ ...copy, draft_id: id, idempotency_key: defaultIdempotencyKey(id) }, false);
                      setSelectedProjectId(copy.project_id);
                      setRecovered(true);
                      remove();
                    })}>{t("capture.recovery.restore")}</Button>
                    <Button size="xs" variant="danger" disabled={mediaBusy} onClick={() => writeRecovery(async () => {
                      await storage.delete(copy.draft_id, revision);
                      remove();
                    }, () => setRecoveryError(true))}>{t("capture.recovery.discard")}</Button>
                  </div>
                </section>
              );
            })}
            {queueSnapshot.storageError ? (
              <div
                role="alert"
                className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger"
              >
                <p>{captureErrorLabel(t, { code: queueSnapshot.storageError })}</p>
                {queueSnapshot.canRetryStorage && (
                  <Button size="xs" variant="secondary" className="mt-1" disabled={mediaBusy || queueSnapshot.flushing}
                    onClick={() => {
                      setActionError(null);
                      setSaveError(null);
                      void queue.retryStorage();
                    }}>
                    {t("capture.draft.retryStorage")}
                  </Button>
                )}
              </div>
            ) : null}
            {!queueSnapshot.loaded ? (
              <p role="status" className="flex items-center gap-1.5 px-1 py-2 text-xs text-secondary">
                <Loader2 className="size-3.5 animate-spin text-brand" aria-hidden="true" />
                {t("capture.draft.loading")}
              </p>
            ) : queueSnapshot.drafts.length === 0 ? (
              <div className="px-1 py-2 text-xs text-secondary" data-testid="capture-drafts-empty">
                <p>{t(capabilities?.screenshots ? "capture.draft.empty" : "capture.draft.emptyImport")}</p>
                {waiting === "offline" && <p className="mt-1 text-xs text-muted">{t("capture.draft.offlineNote")}</p>}
              </div>
            ) : (
              <ul role="list" aria-label={t("capture.draft.title")} className="space-y-1">
                {queueSnapshot.drafts.map((draft) => {
                  const title = draftTitle(draft) || t("capture.draft.untitled");
                  const badge = draftStateBadge(draft, waiting);
                  const itemError = errorFromStored(draft);
                  return (
                    <li
                      key={draft.draft_id}
                      data-draft-id={draft.draft_id}
                      data-upload-state={draft.upload_state}
                      className={cn(
                        "rounded-sm border p-1.5 text-xs transition-colors",
                        workingDraft?.draft_id === draft.draft_id
                          ? "border-brand bg-selected"
                          : "border-subtle bg-panel-raised",
                      )}
                    >
                      <div className="flex items-start justify-between gap-1">
                        <span className="min-w-0 flex-1 truncate font-medium text-primary" title={title}>
                          {title}
                        </span>
                        <Badge variant={badge.variant}>{t(badge.key)}</Badge>
                      </div>
                      <p className="mt-0.5 truncate text-xs text-muted">
                        {t("capture.draft.updated", { when: formatDate(draft.updated_at) })}
                      </p>
                      {itemError ? (
                        <p className="mt-1 text-xs text-danger" data-testid="capture-draft-error">
                          {captureErrorLabel(t, itemError)}
                        </p>
                      ) : null}
                      <div className="mt-1 flex flex-wrap items-center gap-1">
                        <Button
                          variant="secondary"
                          size="xs"
                          aria-label={`${t("capture.draft.restore")}: ${title}`}
                          disabled={mediaBusy}
                          onClick={() => requestReplacement(() => void restoreDraft(draft.draft_id))}
                        >
                          {t("capture.draft.restore")}
                        </Button>
                        {draft.upload_state === "failed" || draft.upload_state === "queued" ? (
                          <>
                            <Button
                              variant="secondary"
                              size="xs"
                              aria-label={`${t("capture.draft.retry")}: ${title}`}
                              disabled={mediaBusy}
                              onClick={() => void queue.retry(draft.draft_id).catch(setSaveError)}
                            >
                              <RefreshCw className="size-3" aria-hidden="true" />
                              {t("capture.draft.retry")}
                            </Button>
                            <Button
                              variant="ghost"
                              size="xs"
                              aria-label={`${t("capture.draft.cancel")}: ${title}`}
                              disabled={mediaBusy}
                              onClick={() => void queue.cancel(draft.draft_id).catch(setSaveError)}
                            >
                              {t("capture.draft.cancel")}
                            </Button>
                          </>
                        ) : null}
                        <IconButton
                          label={`${t("capture.draft.delete")}: ${title}`}
                          disabled={mediaBusy}
                          variant="danger"
                          size="xs"
                          onClick={() => setDeleteTargetId(draft.draft_id)}
                        >
                          <X aria-hidden="true" />
                        </IconButton>
                      </div>
                    </li>
                  );
                })}
              </ul>
            )}
          </PanelBody>
          <PanelFooter className="flex-wrap gap-1">
            <Button variant="secondary" size="xs" disabled={mediaBusy} onClick={openExportDialog}>
              <Download className="size-3" aria-hidden="true" />
              {t("capture.offline.export")}
            </Button>
            <Button variant="secondary" size="xs" disabled={mediaBusy} onClick={openImportDialog}>
              <Upload className="size-3" aria-hidden="true" />
              {t("capture.offline.import")}
            </Button>
          </PanelFooter>
        </Panel>

        <main className="flex min-h-0 min-w-0 flex-1 flex-col">
          {workingDraft ? (
            <CaptureEditor
              key={editorSession}
              draft={workingDraft}
              viewportRef={viewportRef}
              onVideoNavigation={setPlayer}
              editorState={editorState}
              onEditorChange={(next) => handleEditorMutation(next, summary)}
              summary={summary}
              onSummaryChange={(next) => handleEditorMutation(editorState, next)}
              tool={tool}
              onToolChange={setTool}
              colorKey={colorKey}
              onColorChange={setColorKey}
              zoom={zoom}
              onZoomChange={(next) => setZoom(Math.min(4, Math.max(0.5, next)))}
              onNotice={(key) => setNotice({ key, tone: "warning" })}
            />
          ) : (
            <CaptureSetup
              provider={provider}
              capabilities={capabilities}
              capabilitiesLoading={capabilitiesLoading}
              capabilitiesError={capabilitiesError}
              sources={sources}
              sourcesLoading={sourcesLoading}
              sourcesError={sourcesError}
              mode={mode}
              onModeChange={setMode}
              selectedSourceId={selectedSourceId}
              onSelectSource={setSelectedSourceId}
              onRetrySources={() => {
                if (mediaBusy) return;
                clearPreview();
                setSelectedSourceId(null);
                setVideoConsent(false);
                void loadSources();
              }}
              captureBusy={captureBusy}
              draftBusy={saveBusy}
              captureError={captureError}
              onCapture={() => void handleCapture()}
              importBusy={importBusy}
              importError={importError}
              onImportFile={(file) =>
                void handleImportFile(
                  file,
                  file.name.trim() || t("capture.import.fallbackName"),
                )
              }
              region={region}
              frozenScreen={frozenScreen}
              onDiscardPreview={clearPreview}
              onRegionChange={(next) => {
                setRegion(next);
                setRegionError(false);
              }}
              regionError={regionError}
              onRegionInvalid={() => setRegionError(true)}
              videoConsent={videoConsent}
              onVideoConsentChange={setVideoConsent}
              recording={video.recording}
              videoPhase={video.phase}
              videoBusy={video.busy}
              videoError={video.error}
              onStartVideo={() => void handleStartVideo()}
              onStopVideo={() => void handleStopVideo()}
              onCancelVideo={() => void video.finish(false)}
            />
          )}
        </main>

        {workingDraft && <Panel
          className="border-subtle max-md:border-t md:border-l md:max-lg:[contain:size]"
          data-testid="capture-inspector"
        >
          <PanelHeader title={t("capture.editor.notes.title")} className="h-10 px-3" />
          <PanelBody className="space-y-3 p-3 max-md:flex-none max-md:overflow-visible">
            {selectedAnnotations.length === 0 ? (
              <p className="text-xs text-muted" data-testid="capture-notes-empty">
                {t("capture.editor.notes.empty")}
              </p>
            ) : (
              <ul role="list" aria-label={t("capture.editor.notes.title")} className="space-y-2">
                {selectedAnnotations.map((annotation: Annotation) => {
                  const name = annotationDisplayName(annotation, t);
                  const selected = annotation.id === editorState.selectedId;
                  const span = annotationTimeSpan(annotation);
                  return (
                    <li
                      key={annotation.id}
                      data-note-annotation={annotation.id}
                      className={cn(
                        "rounded-sm border p-1.5",
                        selected ? "border-brand bg-selected" : "border-subtle bg-panel-raised",
                      )}
                    >
                      <button
                        type="button"
                        aria-pressed={selected}
                        disabled={waitingForVideo}
                        onClick={() => handleSelectAnnotation(annotation)}
                        className="mb-1 flex w-full flex-wrap items-center justify-between gap-1 rounded-sm text-left text-xs font-medium text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                      >
                        <span className="truncate">{name}</span>
                        <span
                          aria-hidden="true"
                          className="size-2.5 shrink-0 rounded-full border border-default"
                          style={{ backgroundColor: annotation.style.color }}
                        />
                        {span && <span className="basis-full font-mono text-xs tabular-nums text-brand">
                          {formatTimecode(span.startMs)}
                          {span.endMs !== span.startMs && ` – ${formatTimecode(span.endMs)}`}
                        </span>}
                      </button>
                      <Textarea
                        aria-label={t("capture.editor.note.label", { name })}
                        placeholder={t("capture.editor.note.placeholder")}
                        value={annotation.note ?? ""}
                        maxLength={MAX_NOTE_LENGTH}
                        rows={2}
                        onChange={(event) =>
                          handleAnnotationNoteChange(annotation.id, event.target.value)
                        }
                        className="min-h-12 text-xs"
                      />
                    </li>
                  );
                })}
              </ul>
            )}

            <section aria-label={t("capture.destination.title")} className="space-y-1.5 border-t border-subtle pt-2">
              <h2 className="text-xs font-semibold uppercase tracking-wide text-muted">
                {t("capture.destination.title")}
              </h2>
              <label htmlFor="capture-project" className="block text-xs font-medium text-secondary">
                {t("capture.destination.project")}
              </label>
              <Select
                id="capture-project"
                value={selectedProjectId ?? ""}
                onChange={(event) => handleProjectChange(event.target.value)}
              >
                <option value="">{t("capture.destination.projectPlaceholder")}</option>
                {runtime.projects.map((project) => (
                  <option key={project.id} value={project.id}>
                    {project.name}
                    {project.archived ? " (archived)" : ""}
                  </option>
                ))}
              </Select>
              {runtime.projects.length === 0 ? (
                <p className="text-xs text-muted">{t("capture.destination.noProjects")}</p>
              ) : null}
            </section>

            {workingDraft?.kind === "screenshot" && api.conversation && (chatOpen && chatId && selectedProjectId ? (
              <CaptureDiscussion key={chatId} api={api} project={selectedProjectId} capture={chatId}
                projectName={runtime.projects.find(p => p.id === selectedProjectId)?.name ?? selectedProjectId}
                image={workingDraft.media_data_url} onApprove={setApproval} onClose={() => setChatId(null)} />
            ) : (
              <Button size="xs" variant="secondary" disabled={actionBusy !== null || mediaBusy}
                onClick={() => void handleCreateFromCapture("chat")}>{t("chat.open")}</Button>
            ))}
            {!dirty && selectedProjectId && statusDraft?.project_id === selectedProjectId &&
              statusDraft.upload_state === "uploaded" && statusDraft.receipt &&
              <CapturePreviews key={`${selectedProjectId}:${statusDraft.receipt.capture_id}`}
                project={selectedProjectId} capture={statusDraft.receipt.capture_id}
                video={statusDraft.kind === "video"} read={waiting ? undefined : api.preview} />}
            <section aria-label={t("capture.actions.title")} className="space-y-1.5 border-t border-subtle pt-2">
              <div className="flex items-center justify-between gap-1">
                <h2 className="text-xs font-semibold uppercase tracking-wide text-muted">
                  {t("capture.actions.title")}
                </h2>
                {statusBadge ? (
                  <Badge variant={statusBadge.variant} data-testid="capture-status-badge">
                    {t(statusBadge.key)}
                  </Badge>
                ) : null}
              </div>
              {workingDraft.kind === "video" && (
                <p id="capture-video-privacy" className="text-xs text-secondary">
                  {t("capture.video.privacy")}
                </p>
              )}
              <div className="flex flex-wrap items-center gap-1.5">
                <Button
                  variant="secondary"
                  size="xs"
                  disabled={!workingDraft || mediaBusy || actionBusy !== null}
                  onClick={() => void handleSaveDraft(queue.errorFor(workingDraft.draft_id)?.code === "draft_changed")}
                  data-testid="capture-save-draft"
                >
                  {saveBusy ? (
                    <Loader2 className="size-3 animate-spin" aria-hidden="true" />
                  ) : (
                    <Download className="size-3" aria-hidden="true" />
                  )}
                  {t(queue.errorFor(workingDraft.draft_id)?.code === "draft_changed" ? "capture.draft.saveCopy" : "capture.draft.save")}
                </Button>
                <Button
                  variant="primary"
                  size="xs"
                  disabled={!workingDraft || actionBusy !== null || mediaBusy || waitingForVideo}
                  aria-describedby={workingDraft.kind === "video" ? "capture-video-privacy" : undefined}
                  onClick={() => void handleCreateFromCapture("task")}
                  data-testid="capture-create-task"
                >
                  {actionBusy === "task" ? (
                    <Loader2 className="size-3 animate-spin" aria-hidden="true" />
                  ) : (
                    <Send className="size-3" aria-hidden="true" />
                  )}
                  {actionBusy === "task"
                    ? t("capture.actions.createTaskWorking")
                    : t("capture.actions.createTask")}
                </Button>
                <Button
                  variant="secondary"
                  size="xs"
                  disabled={actionBusy !== null || mediaBusy || waitingForVideo || studyExpired ||
                    Boolean(waitingForStudySave) || !(createDesignStudy ?? api.createDesignStudy)}
                  onClick={() => void handleCreateFromCapture("design_study")}
                  aria-describedby={workingDraft.kind === "screenshot" ? "capture-study-context" : "capture-video-privacy"}
                  data-testid="capture-create-study"
                >
                  {actionBusy === "design_study" ? (
                    <Loader2 className="size-3 animate-spin" aria-hidden="true" />
                  ) : (
                    <Send className="size-3" aria-hidden="true" />
                  )}
                  {actionBusy === "design_study"
                    ? t("capture.actions.createStudyWorking")
                    : t("capture.actions.createStudy")}
                </Button>
              </div>
              {workingDraft?.kind === "screenshot" && (
                <p id="capture-study-context" className="text-xs text-muted">
                  {t("capture.designStudy.textContext")}
                </p>
              )}
              {saveError ? (
                <p role="alert" className="text-xs text-danger">
                  {captureErrorLabel(t, saveError)}
                </p>
              ) : null}
              {actionError ? (
                <p role="alert" data-testid="capture-action-error" className="text-xs text-danger">
                  {studyError ? designStudyErrorLabel(t, actionError) : captureErrorLabel(t, actionError)}
                </p>
              ) : null}
              {studyExpired && (
                <Button variant="secondary" size="xs" className="h-auto whitespace-normal py-1"
                  disabled={actionBusy !== null || mediaBusy || waitingForVideo}
                  onClick={() => void handleCreateFromCapture("design_study", true)}>
                  {t("capture.designStudy.replaceExpired")}
                </Button>
              )}
              {statusError && statusDraft?.upload_state === "failed" ? (
                <p role="alert" data-testid="capture-status-error" className="text-xs text-danger">
                  {captureErrorLabel(t, statusError)}
                </p>
              ) : null}
              {statusDraft?.upload_state === "queued" && waiting === "offline" ? (
                <p className="text-xs text-warning">{t("capture.status.offlineBanner")}</p>
              ) : null}
              {statusDraft?.upload_state === "queued" && waiting === "auth" ? (
                <p className="text-xs text-warning">{t("capture.status.authBanner")}</p>
              ) : null}
              {activeDesignStudy && studyBadge ? (
                <div
                  role="status"
                  aria-live="polite"
                  data-testid="capture-design-study-result"
                  data-study-id={activeDesignStudy.study_id}
                  data-project-id={activeDesignStudy.project_id}
                  className="space-y-1.5 rounded-sm border border-default bg-panel p-1.5 text-xs"
                >
                  <div className="flex flex-wrap items-center gap-1.5">
                    <Badge variant={studyBadge.tone}>
                      {t(studyBadge.key)}
                    </Badge>
                    <span
                      className="truncate font-medium text-primary"
                      data-design-study-title="true"
                    >
                      {activeDesignStudy.title}
                    </span>
                  </div>
                  {activeDesignStudy.state === "generating" && <p
                    data-design-study-created="true"
                    className="text-xs font-medium text-success"
                  >
                    {t("capture.designStudy.created")}
                  </p>}
                  <dl className="grid grid-cols-[auto_1fr] gap-x-2 gap-y-0.5 text-xs">
                    <dt className="text-muted">{t("capture.designStudy.studyId")}</dt>
                    <dd
                      className="truncate font-mono text-primary"
                      data-testid="capture-design-study-id"
                    >
                      {activeDesignStudy.study_id}
                    </dd>
                  </dl>
                  <p className="text-xs leading-relaxed text-secondary">
                    {t("capture.designStudy.openHint")}
                  </p>
                  <Button asChild variant="primary" size="xs">
                    <a
                      href={activeDesignStudy.deep_link}
                      data-testid="capture-open-design-study"
                      data-deep-link={activeDesignStudy.deep_link}
                      data-project-id={activeDesignStudy.project_id}
                      data-study-id={activeDesignStudy.study_id}
                      onClick={(event) => {
                        if (!onOpenDesignStudy) return;
                        event.preventDefault();
                        onOpenDesignStudy({
                          projectId: activeDesignStudy.project_id,
                          studyId: activeDesignStudy.study_id,
                        });
                      }}
                    >
                      <ExternalLink className="size-3" aria-hidden="true" />
                      {t("capture.designStudy.open")}
                    </a>
                  </Button>
                </div>
              ) : null}
              {actionResult?.kind === "task" ? (
                <div
                  role="status"
                  data-testid="capture-action-result"
                  className="space-y-1 rounded-sm border border-success-border bg-success-bg p-1.5 text-xs text-secondary"
                >
                  <p className="font-medium text-primary">
                    {t("capture.receipt.createTaskDone")}
                  </p>
                  <p className="truncate font-mono text-primary">
                    {actionResult.receipt.task_id}
                  </p>
                  {onOpenTask ? (
                    <Button
                      variant="secondary"
                      size="xs"
                      data-testid="capture-open-task"
                      onClick={() =>
                        onOpenTask({
                          projectId: actionResult.projectId,
                          taskId: actionResult.receipt.task_id,
                        })
                      }
                    >
                      {t("capture.receipt.openTask")}
                    </Button>
                  ) : null}
                </div>
              ) : null}
            </section>
          </PanelBody>
        </Panel>}
      </div>

      {!shellStatus && <StatusBar
        label={t("capture.title")}
        left={
          <>
            <StatusBarItem
              role="status"
              aria-label={t("capture.connection.aria")}
              data-connection-state={runtime.connection}
              tone={connectionTone(runtime.connection)}
              dot
              data-testid="capture-status-connection"
            >
              {t(connectionLabelKey(runtime.connection))}
            </StatusBarItem>
            <StatusBarItem
              data-auth-state={runtime.authStatus}
              tone={authTone(runtime.authStatus)}
              dot
              data-testid="capture-status-auth"
            >
              {t(AUTH_LABEL_KEYS[runtime.authStatus] ?? "capture.status.auth.signed_out")}
            </StatusBarItem>
          </>
        }
        right={
          <>
            <StatusBarItem>
              {runtime.profileName ? t("capture.status.profile", { profile: runtime.profileName })
                : t("capture.status.noProfile")}
            </StatusBarItem>
            {runtime.keyring && <StatusBarItem>{runtime.keyring}</StatusBarItem>}
          </>
        }
      />}

      <ConfirmDialog
        open={pendingReplacement !== null}
        onOpenChange={(open) => {
          if (!open) setPendingReplacement(null);
        }}
        tone="destructive"
        title={t("capture.draft.discardTitle")}
        description={t("capture.draft.discardDesc")}
        confirmLabel={t("capture.draft.discardConfirm")}
        cancelLabel={t("capture.draft.discardCancel")}
        onConfirm={() => {
          setPendingReplacement(null);
          pendingReplacement?.();
        }}
      />
      <ConfirmDialog
        open={deleteTargetId !== null}
        onOpenChange={(open) => {
          if (!open) setDeleteTargetId(null);
        }}
        tone="destructive"
        title={t("capture.draft.deleteTitle")}
        description={t("capture.draft.deleteDesc")}
        consequencesTitle={t("capture.draft.consequences")}
        consequences={[
          t("capture.draft.deleteConsequence1"),
          t("capture.draft.deleteConsequence2"),
        ]}
        confirmLabel={t("capture.draft.deleteConfirm")}
        cancelLabel={t("capture.offline.close")}
        onCancel={() => setDeleteTargetId(null)}
        onConfirm={() => void handleDeleteDraftConfirm()}
      />

      <Dialog
        open={bundleDialog !== null}
        onOpenChange={(open) => {
          if (!open && !saveBusy) setBundleDialog(null);
        }}
      >
        <DialogContent className="max-w-2xl" showCloseButton={false}>
          <DialogHeader>
            <DialogTitle>
              {bundleDialog?.mode === "import"
                ? t("capture.offline.importTitle")
                : t("capture.offline.exportTitle")}
            </DialogTitle>
            <DialogDescription>
              {bundleDialog?.mode === "import"
                ? t("capture.offline.importDesc")
                : t("capture.offline.exportDesc")}
            </DialogDescription>
          </DialogHeader>
          {bundleDialog?.mode === "export" ? (
            <Textarea
              readOnly
              aria-label={t("capture.offline.bundleJson")}
              data-testid="capture-offline-bundle-json"
              value={bundleDialog.json}
              rows={12}
              className="font-mono text-xs"
            />
          ) : (
            <Textarea
              aria-label={t("capture.offline.bundleJson")}
              data-testid="capture-offline-import-json"
              value={bundleImportText}
              disabled={saveBusy}
              placeholder={t("capture.offline.importPlaceholder")}
              rows={12}
              onChange={(event) => setBundleImportText(event.target.value)}
              className="font-mono text-xs"
            />
          )}
          {bundleError ? (
            <p role="alert" className="text-xs text-danger">
              {captureErrorLabel(t, bundleError)}
            </p>
          ) : null}
          <DialogFooter>
            <Button variant="secondary" size="sm" disabled={saveBusy} onClick={() => setBundleDialog(null)}>
              {t("capture.offline.close")}
            </Button>
            {bundleDialog?.mode === "export" ? (
              <Button variant="primary" size="sm" onClick={handleDownloadBundle}>
                <Download className="size-3.5" aria-hidden="true" />
                {t("capture.offline.download")}
              </Button>
            ) : (
              <Button variant="primary" size="sm" disabled={saveBusy} onClick={() => void handleImportBundle()}>
                <FileJson className="size-3.5" aria-hidden="true" />
                {t("capture.offline.importAction")}
              </Button>
            )}
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}
