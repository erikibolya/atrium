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
import { CaptureEditor } from "./CaptureEditor";
import { CaptureSetup } from "./CaptureSetup";
import { CaptureI18nProvider, useCaptureI18n } from "./i18n";
import type { CaptureMessageKey, CaptureMessageParams } from "./catalog";
import {
  applyDraftEdits,
  defaultIdempotencyKey,
  draftTitle,
  createScreenshotDraft,
  createVideoDraft,
} from "./draft";
import { createRecoveryWriter, recoveryKey, recoveryScope, writeRecovery } from "./recovery";
import {
  buildCaptureDesignStudyBrief,
  captureDesignStudyDeepLink,
  defaultCaptureDesignStudyTitle,
} from "./design-study";
import {
  CaptureApiError,
  captureErrorLabel,
  designStudyErrorLabel,
  toCaptureApiError,
} from "./errors";
import {
  buildOfflineBundle,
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
import { clipboardImageFile, importScreenshotFile } from "./screenshot-import";
import type {
  ApprovedDraft,
  CaptureApi,
  CaptureCapabilities,
  CaptureCreateDesignStudy,
  CaptureDesignStudyResult,
  CaptureDesignStudyTarget,
  CaptureDisplaySource,
  CaptureDraftStorage,
  CaptureLocale,
  CaptureMode,
  CaptureProvider,
  CaptureRuntimeContext,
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
  const collapsed = line.replace(/\s+/g, " ");
  return collapsed.length > 160 ? `${collapsed.slice(0, 157)}…` : collapsed;
}

function deriveCaptureActionTitle(
  draft: DesktopCaptureDraft,
  fallback: string,
): string {
  const summary = firstTitleLine(draft.summary);
  if (summary) return summary;
  for (const annotation of draft.annotations) {
    const note = firstTitleLine(annotation.note);
    if (note) return note;
  }
  const pageTitle = firstTitleLine(draft.page_title);
  if (pageTitle) return pageTitle;
  return fallback;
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
  /** Unsaved edits to annotations, summary or destination in the active editor. */
  onDirtyChange?: (dirty: boolean) => void;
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
  autoFlush = true,
  onOpenTask,
  createDesignStudy,
  onOpenDesignStudy,
  downloadBundle,
  connectionSlot,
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
  const [recoveries, setRecoveries] = React.useState<DesktopCaptureDraft[]>([]);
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
        onRecovery: async (draft) => {
          const ownerKey = await scope;
          if (!ownerKey || !draft.idempotency_key.startsWith(`${ownerKey}:`)) return;
          setRecoveries((items) => items.some(item => item.draft_id === draft.draft_id)
            ? items : [...items, draft]);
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
    setCapabilitiesLoading(true);
    setCapabilitiesError(null);
    setSourcesError(null);
    try {
      const caps = await provider.capabilities();
      if (seq !== loadSeqRef.current) return;
      setCapabilities(caps);
      setCapabilitiesLoading(false);
      if (caps.screenshots || caps.regions || caps.windows) {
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

  React.useEffect(() => {
    void loadSources();
    return () => {
      loadSeqRef.current += 1;
    };
  }, [loadSources]);

  const [mode, setMode] = React.useState<CaptureMode>("screen");
  const [selectedSourceId, setSelectedSourceId] = React.useState<string | null>(null);
  const [region, setRegion] = React.useState<NormalizedRegion | null>(null);
  const [regionError, setRegionError] = React.useState(false);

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
  React.useEffect(() => {
    setRegion(null);
    setRegionError(false);
  }, [mode, selectedSourceId]);
  const selectedSource =
    modeSources.find((source) => source.id === selectedSourceId) ?? null;

  // Capture / video state.
  const [captureBusy, setCaptureBusy] = React.useState(false);
  const [captureError, setCaptureError] = React.useState<unknown>(null);
  const [importBusy, setImportBusy] = React.useState(false);
  const [importError, setImportError] = React.useState<unknown>(null);
  const [videoConsent, setVideoConsent] = React.useState(false);
  const [recording, setRecording] = React.useState<{ startedAt: number; elapsedMs: number } | null>(
    null,
  );
  const [videoBusy, setVideoBusy] = React.useState(false);
  const [videoError, setVideoError] = React.useState<unknown>(null);

  React.useEffect(() => {
    if (!recording) return undefined;
    const startedAt = recording.startedAt;
    const timer = setInterval(() => {
      setRecording((previous) =>
        previous
          ? {
              ...previous,
              elapsedMs: Math.max(0, now().getTime() - startedAt),
            }
          : previous,
      );
    }, 200);
    return () => clearInterval(timer);
  }, [recording?.startedAt, now]);

  // Working draft / editor state.
  const [workingDraft, setWorkingDraft] = React.useState<DesktopCaptureDraft | null>(null);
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
  // An image can finish decoding after the user edits the current draft.
  const dirtyRef = React.useRef(dirty);
  React.useLayoutEffect(() => {
    dirtyRef.current = dirty;
    onDirtyChange?.(dirty);
  }, [dirty, onDirtyChange]);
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
  const [studyError, setStudyError] = React.useState(false);
  const taskKeys = React.useRef(new Map<string, string>());
  const studyAttempt = React.useRef<{ input: string; key: string } | null>(null);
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

  const resetTransientMessages = () => {
    setNotice(null);
    setImportError(null);
    setSaveError(null);
    invalidateAction();
    taskKeys.current.clear();
    studyAttempt.current = null;
  };

  const openDraftInEditor = React.useCallback(
    (draft: DesktopCaptureDraft, restored: boolean) => {
      setRecovered(false);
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
      if (!restored) resetTransientMessages();
      else {
        setNotice(null);
        setImportError(null);
        setSaveError(null);
        invalidateAction();
      }
    },
    [],
  );

  const initialRestoredRef = React.useRef(false);
  React.useEffect(() => {
    if (initialRestoredRef.current || !queueSnapshot.loaded) return;
    if (!initialDraftId) return;
    const found = queueSnapshot.drafts.find((draft) => draft.draft_id === initialDraftId);
    if (found) {
      initialRestoredRef.current = true;
      openDraftInEditor(found, true);
    }
  }, [initialDraftId, openDraftInEditor, queueSnapshot.drafts, queueSnapshot.loaded]);

  const startNewCapture = () => {
    setRecovered(false);
    setWorkingDraft(null);
    setEditorState(createEditorState());
    setSummary("");
    setTool("select");
    setZoom(1);
    setSaveError(null);
    invalidateAction();
    taskKeys.current.clear();
    studyAttempt.current = null;
    setNotice(null);
    setCaptureError(null);
    setImportError(null);
    setVideoError(null);
  };

  const handleCapture = async () => {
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
    if (mode === "region" && !region) {
      setRegionError(true);
      return;
    }
    setCaptureBusy(true);
    try {
      const snapshot =
        mode === "region"
          ? await provider.captureSnapshot({
              mode,
              source_id: selectedSource.id,
              region,
            })
          : await provider.captureSnapshot({ mode, source_id: selectedSource.id });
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
      setCaptureError(toCaptureApiError(error));
    } finally {
      setCaptureBusy(false);
    }
  };

  const handleImportFile = React.useCallback(
    async (file: File, filename?: string) => {
      if (importBusy) return;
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
    [importBusy, now, openDraftInEditor, requestReplacement, selectedProjectId],
  );

  React.useEffect(() => {
    if (typeof window === "undefined") return undefined;
    const handlePaste = (event: ClipboardEvent) => {
      if (importBusy || bundleDialog || deleteTargetId || pendingReplacement || saveBusy || actionBusy) return;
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
  }, [actionBusy, bundleDialog, deleteTargetId, handleImportFile, importBusy, pendingReplacement, saveBusy, t]);

  const handleStartVideo = async () => {
    setVideoError(null);
    const capsVideo = capabilities?.video;
    if (!capsVideo || !capsVideo.available) {
      setVideoError(
        new CaptureApiError({
          code: "video_capture_unavailable",
          message: "Video recording is unavailable on this build.",
        }),
      );
      return;
    }
    if (!videoConsent) {
      setVideoError(
        new CaptureApiError({
          code: "consent_required",
          message: "Recording requires explicit consent.",
        }),
      );
      return;
    }
    if (!selectedSource) {
      setVideoError(
        new CaptureApiError({
          code: "source_required",
          message: "Select a source first.",
        }),
      );
      return;
    }
    setVideoBusy(true);
    try {
      await provider.startVideo({
        source_id: selectedSource.id,
        consent: true,
        max_duration_ms: capsVideo.max_duration_ms,
      });
      setRecording({ startedAt: now().getTime(), elapsedMs: 0 });
    } catch (error) {
      setVideoError(toCaptureApiError(error));
    } finally {
      setVideoBusy(false);
    }
  };

  const handleStopVideo = async () => {
    setVideoBusy(true);
    setVideoError(null);
    try {
      const result = await provider.stopVideo();
      const source = selectedSource;
      const draft = createVideoDraft(
        result,
        {
          mode: mode === "window" ? "window" : "screen",
          source_id: source?.id ?? null,
          source_name: source?.title ?? "",
        },
        {
          now: now(),
          projectId: selectedProjectId,
          taskId: null,
        },
      );
      setRecording(null);
      openDraftInEditor(draft, false);
      setNotice({ key: "capture.video.finished", tone: "success" });
    } catch (error) {
      setRecording(null);
      setVideoError(toCaptureApiError(error));
    } finally {
      setVideoBusy(false);
    }
  };

  const handleCancelVideo = async () => {
    setVideoBusy(true);
    try {
      await provider.cancelVideo();
    } catch {
      // Cancel is best effort; the recording session is cleared either way.
    } finally {
      setRecording(null);
      setVideoBusy(false);
    }
  };

  const persistCurrentDraft = React.useCallback(
    async (surface: "save" | "action" = "save", version = actionVersion.current): Promise<DesktopCaptureDraft | null> => {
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
      const existing = queueSnapshot.drafts.find(
        (draft) => draft.draft_id === workingDraft.draft_id,
      );
      try {
        let result: { draft: DesktopCaptureDraft; forked: boolean };
        if (existing) {
          if (!dirty && !queue.getSnapshot().storageError) return existing;
          result = await queue.editDraft(existing.draft_id, patch);
        } else {
          const edited = applyDraftEdits(workingDraft, patch, now());
          await queue.saveLocal(edited.draft);
          result = { draft: edited.draft, forked: false };
        }
        if (version !== actionVersion.current) return null;
        if (queue.getSnapshot().storageError) {
          throw new CaptureApiError({ code: "storage_error", message: "Draft could not be saved." });
        }
        setRecovered(false);
        setWorkingDraft(result.draft);
        setEditorState(createEditorState(result.draft.annotations));
        setSummary(result.draft.summary);
        setBaselineProjectId(result.draft.project_id);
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
      dirty,
      editorState.annotations,
      now,
      queue,
      queueSnapshot.drafts,
      selectedProjectId,
      summary,
      workingDraft,
    ],
  );

  const handleSaveDraft = async () => {
    setSaveBusy(true);
    setSaveError(null);
    setNotice(null);
    try {
      if (!workingDraft) return;
      const saved = await persistCurrentDraft("save");
      if (saved) {
        setNotice({ key: "capture.draft.saved", tone: "success" });
      }
    } finally {
      setSaveBusy(false);
    }
  };

  const handleCreateFromCapture = async (action: "task" | "design_study" | "chat") => {
    if (!workingDraft || actionBusy) return;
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
    if (waitingReason !== null) {
      setActionError(
        new CaptureApiError({
          code: waitingReason === "auth" ? "auth_required" : "network_error",
          message:
            waitingReason === "auth"
              ? "Sign in to create tasks."
              : "The server is unreachable.",
          status: null,
          retryable: false,
        }),
      );
      return;
    }
    const version = ++actionVersion.current;
    const current = () => version === actionVersion.current;
    setActionBusy(action);
    try {
      let draft = await persistCurrentDraft("action", version);
      if (!draft || !current()) return;
      if (draft.upload_state !== "uploaded" || !draft.receipt) {
        const queued = await queue.enqueue({
          ...draft,
          project_id: selectedProjectId,
          task_id: null,
        });
        if (!current()) return;
        await queue.flush();
        if (!current()) return;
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
        const title = defaultCaptureDesignStudyTitle(draft) || t("capture.actions.defaultStudyTitle");
        try {
          const request = {
            kind: draft.kind,
            project_id: selectedProjectId,
            capture_id: captureId,
            round_id: draft.receipt!.round_id,
            title,
            // The server resolves screenshot notes from the authorized receipt.
            brief: buildCaptureDesignStudyBrief(draft.kind === "screenshot"
              ? { ...draft, url: "", annotations: [] }
              : draft),
          };
          const input = JSON.stringify([draft.draft_id, request]);
          if (studyAttempt.current?.input !== input) {
            studyAttempt.current = { input, key: `desktop-design_study:${newUuidV7(now().getTime())}` };
          }
          const study = await startStudy({ ...request, idempotency_key: studyAttempt.current.key });
          if (!current()) return;
          if (study.project_id !== selectedProjectId || !isUuidV7(study.study_id)) {
            throw new CaptureApiError({ code: "invalid_response", message: "Invalid study." });
          }
          studyAttempt.current = null;
          setActionResult({ kind: action, study: {
            ...study,
            deep_link: captureDesignStudyDeepLink(selectedProjectId, study.study_id),
          } });
          setNotice({ key: "capture.designStudy.created", tone: "success" });
        } catch (error) {
          if (current()) setStudyError(true);
          throw error;
        }
        return;
      }
      const taskScope = `${draft.draft_id}:${captureId}`;
      const idempotencyKey = taskKeys.current.get(taskScope) ?? `desktop-task:${newUuidV7(now().getTime())}`;
      taskKeys.current.set(taskScope, idempotencyKey);
      const result = await api.createTaskFromCapture({
        capture_id: captureId,
        idempotency_key: idempotencyKey,
        request: {
          title: deriveCaptureActionTitle(draft, t("capture.actions.defaultTaskTitle")),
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
      if (current()) setActionError(toCaptureApiError(error));
    } finally {
      if (current()) setActionBusy(null);
    }
  };

  const handleEditorMutation = React.useCallback(
    (nextState: AnnotationEditorState, nextSummary: string) => {
      setEditorState(nextState);
      setSummary(nextSummary);
      setActionResult(null);
      setActionError(null);
      if (!workingDraft || (nextState.annotations === editorState.annotations && nextSummary === summary)) return;
      invalidateAction();
      const existing = queueSnapshot.drafts.find(
        (draft) => draft.draft_id === workingDraft.draft_id,
      );
      if (!existing) return;
      if (existing.upload_state === "uploaded") {
        // An automatic fork in the regular list would expose unsaved changes
        // outside this identity. Scoped editors fork on explicit save instead.
        if (scope) return;
        void (async () => {
          try {
            const result = await queue.editDraft(existing.draft_id, {
              annotations: nextState.annotations,
              summary: nextSummary,
            });
            setWorkingDraft(result.draft);
            if (result.forked) {
              setNotice({ key: "capture.submit.editForked", tone: "info" });
            }
          } catch (error) {
            setActionError(toCaptureApiError(error));
          }
        })();
      } else if (existing.upload_state === "queued" || existing.upload_state === "uploading") {
        void queue.cancel(existing.draft_id);
      }
    },
    [editorState.annotations, invalidateAction, queue, queueSnapshot.drafts, scope, summary, workingDraft],
  );

  const handleAnnotationNoteChange = (annotationId: string, note: string) => {
    try {
      const next = updateAnnotationNote(editorState, annotationId, note);
      handleEditorMutation(next, summary);
    } catch (error) {
      setActionError(toCaptureApiError(error));
    }
  };

  const handleSelectAnnotation = (annotationId: string) => {
    setEditorState(selectAnnotation(editorState, annotationId));
  };

  const handleDeleteDraftConfirm = async () => {
    const target = deleteTargetId;
    setDeleteTargetId(null);
    if (!target) return;
    await queue.deleteDraft(target);
    if (workingDraft?.draft_id === target) {
      startNewCapture();
    }
  };

  const handleProjectChange = (value: string) => {
    setSelectedProjectId(value === "" ? null : value);
    invalidateAction();
    setNotice(null);
    if (workingDraft) {
      const existing = queueSnapshot.drafts.find(
        (draft) => draft.draft_id === workingDraft.draft_id,
      );
      if (existing?.upload_state === "queued" || existing?.upload_state === "failed") {
        void queue.cancel(existing.draft_id);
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
      setBundleError(toCaptureApiError(error));
    }
  };

  const openImportDialog = () => {
    setBundleError(null);
    setBundleImportText("");
    setBundleDialog({ mode: "import", json: "" });
  };

  const handleImportBundle = async () => {
    setBundleError(null);
    try {
      const bundle = parseOfflineBundle(bundleImportText);
      const imported = importedDraftsFromBundle(bundle, now());
      await queue.upsertMany(imported);
      setBundleDialog(null);
      setNotice({
        key: "capture.offline.imported",
        params: { count: imported.length },
        tone: "success",
      });
    } catch (error) {
      setBundleError(
        new CaptureApiError({
          code: "offline_bundle_invalid",
          message: toCaptureApiError(error).message,
        }),
      );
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
      data-update-pending={Boolean(dirty || (workingDraft && !storedDraft) || recording ||
        captureBusy || videoBusy || actionBusy || importBusy || saveBusy || queueSnapshot.storageError ||
        queueSnapshot.drafts.some(draft => draft.upload_state === "uploading"))}
      className={cn(
        "flex h-full min-h-0 min-w-0 flex-col bg-window text-primary",
        className,
      )}
    >
      <header className="flex h-9 shrink-0 items-center gap-2 border-b border-subtle bg-toolbar px-2.5">
        <ImageIcon className="size-4 text-brand" aria-hidden="true" />
        <h1 className="text-xs font-semibold text-primary">{t("capture.title")}</h1>
        <span className="hidden truncate text-xs text-muted lg:inline">
          {t("capture.subtitle")}
        </span>
        <div className="ml-auto flex items-center gap-1.5">
          {connectionSlot}
          <span
            role="status"
            aria-label={t("capture.connection.aria")}
            data-connection-state={runtime.connection}
            className="inline-flex h-6 items-center gap-1 rounded-full border border-default bg-panel-raised px-2 text-xs text-secondary"
          >
            <span
              aria-hidden="true"
              className={cn(
                "size-1.5 rounded-full",
                runtime.connection === "online" || runtime.connection === "unknown"
                  ? "bg-success"
                  : runtime.connection === "reconnecting"
                    ? "bg-warning"
                    : "bg-danger",
              )}
            />
            {t(connectionLabelKey(runtime.connection))}
          </span>
          <span
            role="status"
            data-auth-state={runtime.authStatus}
            className="inline-flex h-6 items-center gap-1 rounded-full border border-default bg-panel-raised px-2 text-xs text-secondary"
          >
            <span
              aria-hidden="true"
              className={cn(
                "size-1.5 rounded-full",
                runtime.authStatus === "authenticated"
                  ? "bg-success"
                  : runtime.authStatus === "loading"
                    ? "bg-info"
                    : "bg-warning",
              )}
            />
            {t(AUTH_LABEL_KEYS[runtime.authStatus] ?? "capture.status.auth.signed_out")}
          </span>
        </div>
      </header>

      {runtime.profileId || runtime.profileName ? (
        <div className="flex shrink-0 flex-wrap items-center gap-2 border-b border-subtle bg-panel px-2.5 py-1 text-xs text-muted">
          <span>
            {runtime.profileName
              ? t("capture.status.profile", { profile: runtime.profileName })
              : t("capture.status.noProfile")}
          </span>
          {runtime.keyring ? <span>{runtime.keyring}</span> : null}
          <span data-testid="capture-header-drafts">
            {t("capture.status.drafts", { count: i18n.formatNumber(queueSnapshot.drafts.length) })}
          </span>
          <span data-testid="capture-header-queue">
            {t("capture.status.queue", {
              queued: i18n.formatNumber(queuedCount),
              failed: i18n.formatNumber(failedCount),
            })}
          </span>
        </div>
      ) : null}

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

      <div className="flex min-h-0 flex-1">
        <Panel
          className="w-60 shrink-0 border-r border-subtle"
          data-testid="capture-drafts-panel"
        >
          <PanelHeader
            title={t("capture.draft.title")}
            actions={
              <Button variant="secondary" size="xs" onClick={() => requestReplacement(startNewCapture)}>
                {t("capture.draft.new")}
              </Button>
            }
          />
          <PanelBody className="space-y-2 p-1.5">
            {recoveryError && <p role="alert" className="text-xs text-danger">{t("capture.recovery.error")}</p>}
            {queueSnapshot.loaded && recoveries.map((copy) => {
              if (!copy.idempotency_key.endsWith(`:${runtime.activeProjectId ?? ""}`)) return null;
              if (runtime.activeProjectId && !runtime.projects.some(p => p.id === runtime.activeProjectId)) return null;
              if (copy.project_id && !runtime.projects.some(p => p.id === copy.project_id)) return null;
              const remove = () => setRecoveries(items => items.filter(item => item !== copy));
              return (
                <section key={copy.draft_id} className="space-y-1 rounded-sm border border-warning-border bg-warning-bg p-2 text-xs">
                  <p>{t("capture.recovery.found", { when: formatDate(copy.updated_at) })}</p>
                  <div className="flex flex-wrap gap-1">
                    <Button size="xs" onClick={() => requestReplacement(() => {
                      initialRestoredRef.current = true;
                      const id = newUuidV7(now().getTime());
                      writer.resume(copy.draft_id);
                      openDraftInEditor({ ...copy, draft_id: id, idempotency_key: defaultIdempotencyKey(id) }, false);
                      setSelectedProjectId(copy.project_id);
                      setRecovered(true);
                      remove();
                    })}>{t("capture.recovery.restore")}</Button>
                    <Button size="xs" variant="danger" onClick={() => writeRecovery(async () => {
                      await storage.delete(copy.draft_id);
                      remove();
                    }, () => setRecoveryError(true))}>{t("capture.recovery.discard")}</Button>
                  </div>
                </section>
              );
            })}
            {queueSnapshot.storageError ? (
              <p
                role="alert"
                className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger"
              >
                {t("capture.error.storage")}
              </p>
            ) : null}
            {!queueSnapshot.loaded ? (
              <p role="status" className="flex items-center gap-1.5 px-1 py-2 text-xs text-secondary">
                <Loader2 className="size-3.5 animate-spin text-brand" aria-hidden="true" />
                {t("capture.draft.loading")}
              </p>
            ) : queueSnapshot.drafts.length === 0 ? (
              <div className="px-1 py-2 text-xs text-secondary" data-testid="capture-drafts-empty">
                <p>{t("capture.draft.empty")}</p>
                <p className="mt-1 text-xs text-muted">{t("capture.draft.offlineNote")}</p>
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
                          onClick={() => requestReplacement(() => openDraftInEditor(draft, true))}
                        >
                          {t("capture.draft.restore")}
                        </Button>
                        {draft.upload_state === "failed" || draft.upload_state === "queued" ? (
                          <>
                            <Button
                              variant="secondary"
                              size="xs"
                              aria-label={`${t("capture.draft.retry")}: ${title}`}
                              onClick={() => void queue.retry(draft.draft_id)}
                            >
                              <RefreshCw className="size-3" aria-hidden="true" />
                              {t("capture.draft.retry")}
                            </Button>
                            <Button
                              variant="ghost"
                              size="xs"
                              aria-label={`${t("capture.draft.cancel")}: ${title}`}
                              onClick={() => void queue.cancel(draft.draft_id)}
                            >
                              {t("capture.draft.cancel")}
                            </Button>
                          </>
                        ) : null}
                        <IconButton
                          label={`${t("capture.draft.delete")}: ${title}`}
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
            <Button variant="secondary" size="xs" onClick={openExportDialog}>
              <Download className="size-3" aria-hidden="true" />
              {t("capture.offline.export")}
            </Button>
            <Button variant="secondary" size="xs" onClick={openImportDialog}>
              <Upload className="size-3" aria-hidden="true" />
              {t("capture.offline.import")}
            </Button>
          </PanelFooter>
        </Panel>

        <main className="flex min-h-0 min-w-0 flex-1 flex-col">
          {workingDraft ? (
            <CaptureEditor
              draft={workingDraft}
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
              onRetrySources={() => void loadSources()}
              captureBusy={captureBusy}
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
              onRegionChange={(next) => {
                setRegion(next);
                setRegionError(false);
              }}
              regionError={regionError}
              onRegionInvalid={() => setRegionError(true)}
              videoConsent={videoConsent}
              onVideoConsentChange={setVideoConsent}
              recording={recording}
              videoBusy={videoBusy}
              videoError={videoError}
              onStartVideo={() => void handleStartVideo()}
              onStopVideo={() => void handleStopVideo()}
              onCancelVideo={() => void handleCancelVideo()}
            />
          )}
        </main>

        <Panel
          className="w-72 shrink-0 border-l border-subtle"
          data-testid="capture-inspector"
        >
          <PanelHeader title={t("capture.editor.notes.title")} />
          <PanelBody className="space-y-3 p-2">
            {!workingDraft ? (
              <p className="text-xs text-muted">{t("capture.editor.notes.empty")}</p>
            ) : selectedAnnotations.length === 0 ? (
              <p className="text-xs text-muted" data-testid="capture-notes-empty">
                {t("capture.editor.notes.empty")}
              </p>
            ) : (
              <ul role="list" aria-label={t("capture.editor.notes.title")} className="space-y-2">
                {selectedAnnotations.map((annotation: Annotation) => {
                  const name = annotationDisplayName(annotation, t);
                  const selected = annotation.id === editorState.selectedId;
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
                        onClick={() => handleSelectAnnotation(annotation.id)}
                        className="mb-1 flex w-full items-center justify-between gap-1 rounded-sm text-left text-xs font-medium text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                      >
                        <span className="truncate">{name}</span>
                        <span
                          aria-hidden="true"
                          className="size-2.5 shrink-0 rounded-full border border-default"
                          style={{ backgroundColor: annotation.style.color }}
                        />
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
              <Button size="xs" variant="secondary" disabled={actionBusy !== null || saveBusy}
                onClick={() => void handleCreateFromCapture("chat")}>{t("chat.open")}</Button>
            ))}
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
              <div className="flex flex-wrap items-center gap-1.5">
                <Button
                  variant="secondary"
                  size="xs"
                  disabled={!workingDraft || saveBusy || actionBusy !== null}
                  onClick={() => void handleSaveDraft()}
                  data-testid="capture-save-draft"
                >
                  {saveBusy ? (
                    <Loader2 className="size-3 animate-spin" aria-hidden="true" />
                  ) : (
                    <Download className="size-3" aria-hidden="true" />
                  )}
                  {t("capture.draft.save")}
                </Button>
                <Button
                  variant="primary"
                  size="xs"
                  disabled={!workingDraft || actionBusy !== null || saveBusy}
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
                  disabled={!workingDraft || actionBusy !== null || saveBusy || !(createDesignStudy ?? api.createDesignStudy)}
                  onClick={() => void handleCreateFromCapture("design_study")}
                  aria-describedby={workingDraft?.kind === "screenshot" ? "capture-study-context" : undefined}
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
              {activeDesignStudy ? (
                <div
                  role="status"
                  aria-live="polite"
                  data-testid="capture-design-study-result"
                  data-study-id={activeDesignStudy.study_id}
                  data-project-id={activeDesignStudy.project_id}
                  className="space-y-1.5 rounded-sm border border-success-border bg-panel p-1.5 text-xs"
                >
                  <div className="flex flex-wrap items-center gap-1.5">
                    <Badge variant="success">
                      {t("capture.designStudy.generating")}
                    </Badge>
                    <span
                      className="truncate font-medium text-primary"
                      data-design-study-title="true"
                    >
                      {activeDesignStudy.title}
                    </span>
                  </div>
                  <p
                    data-design-study-created="true"
                    className="text-xs font-medium text-success"
                  >
                    {t("capture.designStudy.created")}
                  </p>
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
        </Panel>
      </div>

      <StatusBar
        label={t("capture.title")}
        left={
          <>
            <StatusBarItem
              tone={connectionTone(runtime.connection)}
              dot
              data-testid="capture-status-connection"
            >
              {t(connectionLabelKey(runtime.connection))}
            </StatusBarItem>
            <StatusBarItem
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
            <StatusBarItem data-testid="capture-status-drafts">
              {t("capture.status.drafts", {
                count: i18n.formatNumber(queueSnapshot.drafts.length),
              })}
            </StatusBarItem>
            <StatusBarItem
              tone={failedCount > 0 ? "warning" : "neutral"}
              data-testid="capture-status-queue"
            >
              {t("capture.status.queue", {
                queued: i18n.formatNumber(queuedCount),
                failed: i18n.formatNumber(failedCount),
              })}
            </StatusBarItem>
          </>
        }
      />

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
          if (!open) setBundleDialog(null);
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
            <Button variant="secondary" size="sm" onClick={() => setBundleDialog(null)}>
              {t("capture.offline.close")}
            </Button>
            {bundleDialog?.mode === "export" ? (
              <Button variant="primary" size="sm" onClick={handleDownloadBundle}>
                <Download className="size-3.5" aria-hidden="true" />
                {t("capture.offline.download")}
              </Button>
            ) : (
              <Button variant="primary" size="sm" onClick={() => void handleImportBundle()}>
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
