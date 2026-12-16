import * as React from "react";
import {
  CircleAlert,
  Download,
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
  Input,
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
import { CaptureEditor } from "./CaptureEditor";
import { CaptureSetup } from "./CaptureSetup";
import { CaptureI18nProvider, useCaptureI18n } from "./i18n";
import type { CaptureMessageKey, CaptureMessageParams } from "./catalog";
import {
  applyDraftEdits,
  draftTitle,
  createScreenshotDraft,
  createVideoDraft,
} from "./draft";
import { CaptureApiError, captureErrorLabel, toCaptureApiError } from "./errors";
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
  CaptureApi,
  CaptureCapabilities,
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

export interface CaptureModuleProps {
  provider: CaptureProvider;
  api: CaptureApi;
  storage: CaptureDraftStorage;
  runtime: CaptureRuntimeContext;
  locale?: CaptureLocale;
  now?: () => Date;
  initialDraftId?: string;
  /** Default true; tests can disable timer-driven retry scheduling. */
  autoFlush?: boolean;
  onOpenTask?: (task: { projectId: string; taskId: string }) => void;
  onOpenHub?: () => void;
  downloadBundle?: (filename: string, json: string) => void;
  /** Reserved for P6-05 pairing/connection status; rendered in the header. */
  connectionSlot?: React.ReactNode;
  className?: string;
}

export function CaptureModule(props: CaptureModuleProps) {
  return (
    <CaptureI18nProvider locale={props.locale ?? "en"}>
      <CaptureModuleInner {...props} />
    </CaptureI18nProvider>
  );
}

function CaptureModuleInner({
  provider,
  api,
  storage,
  runtime,
  now: nowProp,
  initialDraftId,
  autoFlush = true,
  onOpenTask,
  onOpenHub,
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

  const queue = React.useMemo(
    () =>
      new CaptureQueue({
        storage,
        api,
        now,
        getContext: () => runtimeRef.current,
        autoSchedule: autoFlush,
      }),
    [storage, api, now, autoFlush],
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
  const [dirty, setDirty] = React.useState(false);
  const [selectedProjectId, setSelectedProjectId] = React.useState<string | null>(() => {
    const active = runtime.activeProjectId;
    if (active && runtime.projects.some((project) => project.id === active)) return active;
    return null;
  });
  const [taskIdInput, setTaskIdInput] = React.useState("");
  const [notice, setNotice] = React.useState<CaptureNotice | null>(null);
  const [saveBusy, setSaveBusy] = React.useState(false);
  const [saveError, setSaveError] = React.useState<unknown>(null);
  const [submitBusy, setSubmitBusy] = React.useState(false);
  const [submitError, setSubmitError] = React.useState<unknown>(null);
  const [deleteTargetId, setDeleteTargetId] = React.useState<string | null>(null);

  // Receipt task actions.
  const [taskTitle, setTaskTitle] = React.useState("");
  const [attachTaskId, setAttachTaskId] = React.useState("");
  const [taskActionBusy, setTaskActionBusy] = React.useState<"create" | "attach" | null>(null);
  const [taskActionError, setTaskActionError] = React.useState<unknown>(null);
  const [taskActionResult, setTaskActionResult] = React.useState<{
    kind: "create" | "attach";
    receipt: CaptureTaskReceipt;
  } | null>(null);
  const [taskActionKeys, setTaskActionKeys] = React.useState<Record<string, string>>({});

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
  const waiting = captureWaitingReason(runtime);
  const queuedCount = queueSnapshot.drafts.filter((draft) => draft.upload_state === "queued").length;
  const failedCount = queueSnapshot.drafts.filter((draft) => draft.upload_state === "failed").length;
  const receipt =
    statusDraft?.upload_state === "uploaded" && statusDraft.receipt ? statusDraft.receipt : null;

  const resetTransientMessages = () => {
    setNotice(null);
    setImportError(null);
    setSaveError(null);
    setSubmitError(null);
    setTaskActionError(null);
    setTaskActionResult(null);
    setTaskActionKeys({});
    setTaskTitle("");
    setAttachTaskId("");
  };

  const openDraftInEditor = React.useCallback(
    (draft: DesktopCaptureDraft, restored: boolean) => {
      setWorkingDraft(draft);
      setEditorState(createEditorState(draft.annotations));
      setSummary(draft.summary);
      setSelectedProjectId(
        draft.project_id ??
          (runtimeRef.current.activeProjectId &&
          runtimeRef.current.projects.some((p) => p.id === runtimeRef.current.activeProjectId)
            ? runtimeRef.current.activeProjectId
            : null),
      );
      setTaskIdInput(draft.task_id ?? "");
      setTool("select");
      setZoom(1);
      setDirty(false);
      if (!restored) resetTransientMessages();
      else {
        setNotice(null);
        setImportError(null);
        setSaveError(null);
        setSubmitError(null);
        setTaskActionError(null);
        setTaskActionResult(null);
        setTaskActionKeys({});
        setTaskTitle("");
        setAttachTaskId("");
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
    setWorkingDraft(null);
    setEditorState(createEditorState());
    setSummary("");
    setTool("select");
    setZoom(1);
    setDirty(false);
    setSaveError(null);
    setSubmitError(null);
    setTaskActionError(null);
    setTaskActionResult(null);
    setTaskActionKeys({});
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
      const trimmedTask = taskIdInput.trim();
      const draft = createScreenshotDraft(snapshot, {
        now: now(),
        projectId:
          selectedProjectId ??
          (runtime.activeProjectId && isUuidV7(runtime.activeProjectId)
            ? runtime.activeProjectId
            : null),
        taskId: trimmedTask && isUuidV7(trimmedTask) ? trimmedTask : null,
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
        const trimmedTask = taskIdInput.trim();
        const draft = createScreenshotDraft(snapshot, {
          now: now(),
          projectId:
            selectedProjectId ??
            (runtimeRef.current.activeProjectId &&
            isUuidV7(runtimeRef.current.activeProjectId)
              ? runtimeRef.current.activeProjectId
              : null),
          taskId: trimmedTask && isUuidV7(trimmedTask) ? trimmedTask : null,
        });
        openDraftInEditor(draft, false);
        setNotice({ key: "capture.import.success", tone: "success" });
      } catch (error) {
        setImportError(error);
      } finally {
        setImportBusy(false);
      }
    },
    [importBusy, now, openDraftInEditor, selectedProjectId, taskIdInput],
  );

  React.useEffect(() => {
    if (typeof window === "undefined") return undefined;
    const handlePaste = (event: ClipboardEvent) => {
      if (importBusy || bundleDialog || deleteTargetId) return;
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
  }, [bundleDialog, deleteTargetId, handleImportFile, importBusy, t]);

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
          taskId: taskIdInput.trim() && isUuidV7(taskIdInput.trim()) ? taskIdInput.trim() : null,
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

  const persistCurrentDraft = React.useCallback(async (): Promise<DesktopCaptureDraft | null> => {
    if (!workingDraft) return null;
    const trimmedTask = taskIdInput.trim();
    if (trimmedTask !== "" && !isUuidV7(trimmedTask)) {
      setSubmitError(
        new CaptureApiError({
          code: "validation_failed",
          message: "Task ID must be a canonical UUIDv7.",
        }),
      );
      return null;
    }
    const taskId = trimmedTask === "" ? null : trimmedTask;
    if (selectedProjectId !== null && !isUuidV7(selectedProjectId)) {
      setSubmitError(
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
      task_id: taskId,
    };
    const existing = queueSnapshot.drafts.find(
      (draft) => draft.draft_id === workingDraft.draft_id,
    );
    try {
      let result: { draft: DesktopCaptureDraft; forked: boolean };
      if (existing) {
        if (!dirty) return existing;
        result = await queue.editDraft(existing.draft_id, patch);
      } else {
        const edited = applyDraftEdits(workingDraft, patch, now());
        await queue.saveLocal(edited.draft);
        result = { draft: edited.draft, forked: false };
      }
      setWorkingDraft(result.draft);
      setEditorState(createEditorState(result.draft.annotations));
      setSummary(result.draft.summary);
      setDirty(false);
      if (result.forked) {
        setNotice({ key: "capture.submit.editForked", tone: "info" });
      }
      return result.draft;
    } catch (error) {
      const typed = toCaptureApiError(error);
      setSaveError(typed);
      return null;
    }
  }, [
    editorState.annotations,
    dirty,
    now,
    queue,
    queueSnapshot.drafts,
    selectedProjectId,
    summary,
    taskIdInput,
    workingDraft,
  ]);

  const handleSaveDraft = async () => {
    setSaveBusy(true);
    setSaveError(null);
    setNotice(null);
    try {
      if (!workingDraft) return;
      const saved = await persistCurrentDraft();
      if (saved) {
        setNotice({ key: "capture.draft.saved", tone: "success" });
      }
    } finally {
      setSaveBusy(false);
    }
  };

  const handleSubmit = async () => {
    if (!workingDraft) return;
    setSubmitError(null);
    if (!selectedProjectId || !isUuidV7(selectedProjectId)) {
      setSubmitError(
        new CaptureApiError({
          code: "project_required",
          message: "Select a project before uploading.",
        }),
      );
      return;
    }
    const trimmedTask = taskIdInput.trim();
    if (trimmedTask !== "" && !isUuidV7(trimmedTask)) {
      setSubmitError(
        new CaptureApiError({
          code: "validation_failed",
          message: "Task ID must be a canonical UUIDv7.",
        }),
      );
      return;
    }
    setSubmitBusy(true);
    try {
      const existing = queueSnapshot.drafts.find(
        (draft) => draft.draft_id === workingDraft.draft_id,
      );
      let draft: DesktopCaptureDraft | null;
      if (existing && !dirty) {
        draft = existing;
      } else {
        draft = await persistCurrentDraft();
      }
      if (!draft) return;
      if (draft.upload_state === "uploaded") {
        setNotice({ key: "capture.submit.success", tone: "success" });
        return;
      }
      if (draft.upload_state === "uploading" || (draft.upload_state === "queued" && !dirty)) {
        setNotice({ key: "capture.submit.queued", tone: "info" });
        await queue.onContextChanged();
        return;
      }
      const queued = await queue.enqueue({
        ...draft,
        project_id: selectedProjectId,
        task_id: trimmedTask === "" ? null : trimmedTask,
      });
      setWorkingDraft(queued);
      setEditorState(createEditorState(queued.annotations));
      setSummary(queued.summary);
      setDirty(false);
      setNotice({ key: "capture.submit.queued", tone: "info" });
    } catch (error) {
      setSubmitError(toCaptureApiError(error));
    } finally {
      setSubmitBusy(false);
    }
  };

  const handleEditorMutation = React.useCallback(
    (nextState: AnnotationEditorState, nextSummary: string) => {
      setEditorState(nextState);
      setSummary(nextSummary);
      if (!workingDraft) return;
      setDirty(true);
      const existing = queueSnapshot.drafts.find(
        (draft) => draft.draft_id === workingDraft.draft_id,
      );
      if (!existing) return;
      if (existing.upload_state === "uploaded") {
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
            setSubmitError(toCaptureApiError(error));
          }
        })();
      } else if (existing.upload_state === "queued" || existing.upload_state === "uploading") {
        void queue.cancel(existing.draft_id);
      }
    },
    [queue, queueSnapshot.drafts, workingDraft],
  );

  const handleAnnotationNoteChange = (annotationId: string, note: string) => {
    try {
      const next = updateAnnotationNote(editorState, annotationId, note);
      handleEditorMutation(next, summary);
    } catch (error) {
      setSubmitError(toCaptureApiError(error));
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
    setDirty(true);
    if (workingDraft) {
      const existing = queueSnapshot.drafts.find(
        (draft) => draft.draft_id === workingDraft.draft_id,
      );
      if (existing?.upload_state === "queued" || existing?.upload_state === "failed") {
        void queue.cancel(existing.draft_id);
      }
    }
  };

  const handleTaskIdChange = (value: string) => {
    setTaskIdInput(value);
    setDirty(true);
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

  const taskKeyFor = (scope: string): string => {
    const existing = taskActionKeys[scope];
    if (existing) return existing;
    const key = `desktop-${scope}:${newUuidV7(now().getTime())}`;
    setTaskActionKeys((previous) => ({ ...previous, [scope]: key }));
    return key;
  };

  const handleCreateTask = async () => {
    if (!receipt) {
      setTaskActionError(
        new CaptureApiError({ code: "validation_failed", message: "Upload the capture first." }),
      );
      return;
    }
    const title = taskTitle.trim();
    if (title === "") {
      setTaskActionError(
        new CaptureApiError({
          code: "task_title_required",
          message: "Enter a task title.",
        }),
      );
      return;
    }
    const scope = `task:${receipt.capture_id}`;
    const key = taskKeyFor(scope);
    setTaskActionBusy("create");
    setTaskActionError(null);
    try {
      const result = await api.createTaskFromCapture({
        capture_id: receipt.capture_id,
        idempotency_key: key,
        request: { title, kind: "visual_task" },
      });
      setTaskActionResult({ kind: "create", receipt: result });
      setTaskActionKeys((previous) => {
        const next = { ...previous };
        delete next[scope];
        return next;
      });
    } catch (error) {
      setTaskActionError(toCaptureApiError(error));
    } finally {
      setTaskActionBusy(null);
    }
  };

  const handleAttachCapture = async () => {
    if (!receipt) {
      setTaskActionError(
        new CaptureApiError({ code: "validation_failed", message: "Upload the capture first." }),
      );
      return;
    }
    const taskId = attachTaskId.trim();
    if (taskId === "" || !isUuidV7(taskId)) {
      setTaskActionError(
        new CaptureApiError({
          code: "task_id_required",
          message: "Enter a task ID.",
        }),
      );
      return;
    }
    const scope = `attach:${receipt.capture_id}`;
    const key = taskKeyFor(scope);
    setTaskActionBusy("attach");
    setTaskActionError(null);
    try {
      const result = await api.attachCapture({
        capture_id: receipt.capture_id,
        idempotency_key: key,
        request: {
          task_id: taskId,
          kind: "intake",
          ...(summary.trim() === "" ? {} : { summary: summary.trim() }),
        },
      });
      setTaskActionResult({ kind: "attach", receipt: result });
      setTaskActionKeys((previous) => {
        const next = { ...previous };
        delete next[scope];
        return next;
      });
    } catch (error) {
      setTaskActionError(toCaptureApiError(error));
    } finally {
      setTaskActionBusy(null);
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
      className={cn(
        "flex h-full min-h-0 min-w-0 flex-col bg-window text-primary",
        className,
      )}
    >
      <header className="flex h-9 shrink-0 items-center gap-2 border-b border-subtle bg-toolbar px-2.5">
        <ImageIcon className="size-4 text-brand" aria-hidden="true" />
        <h1 className="text-xs font-semibold text-primary">{t("capture.title")}</h1>
        <span className="hidden truncate text-[11px] text-muted lg:inline">
          {t("capture.subtitle")}
        </span>
        <div className="ml-auto flex items-center gap-1.5">
          {connectionSlot}
          <span
            role="status"
            aria-label={t("capture.connection.aria")}
            data-connection-state={runtime.connection}
            className="inline-flex h-6 items-center gap-1 rounded-full border border-default bg-panel-raised px-2 text-[11px] text-secondary"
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
            className="inline-flex h-6 items-center gap-1 rounded-full border border-default bg-panel-raised px-2 text-[11px] text-secondary"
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
        <div className="flex shrink-0 flex-wrap items-center gap-2 border-b border-subtle bg-panel px-2.5 py-1 text-[11px] text-muted">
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
          className="flex shrink-0 items-center gap-2 border-b border-warning-border bg-warning-bg px-2.5 py-1 text-[11px] text-warning"
        >
          <CircleAlert className="size-3.5 shrink-0" aria-hidden="true" />
          {t("capture.status.offlineBanner")}
        </div>
      ) : null}
      {runtime.authStatus !== "authenticated" && runtime.authStatus !== "loading" ? (
        <div
          role="status"
          data-testid="capture-auth-banner"
          className="flex shrink-0 items-center gap-2 border-b border-info-border bg-info-bg px-2.5 py-1 text-[11px] text-info"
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
            "shrink-0 border-b px-2.5 py-1 text-[11px]",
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
              <Button variant="secondary" size="xs" onClick={startNewCapture}>
                {t("capture.draft.new")}
              </Button>
            }
          />
          <PanelBody className="space-y-2 p-1.5">
            {queueSnapshot.storageError ? (
              <p
                role="alert"
                className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-[11px] text-danger"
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
                <p className="mt-1 text-[11px] text-muted">{t("capture.draft.offlineNote")}</p>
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
                      <p className="mt-0.5 truncate text-[10px] text-muted">
                        {t("capture.draft.updated", { when: formatDate(draft.updated_at) })}
                      </p>
                      {itemError ? (
                        <p className="mt-1 text-[10px] text-danger" data-testid="capture-draft-error">
                          {captureErrorLabel(t, itemError)}
                        </p>
                      ) : null}
                      <div className="mt-1 flex flex-wrap items-center gap-1">
                        <Button
                          variant="secondary"
                          size="xs"
                          aria-label={`${t("capture.draft.restore")}: ${title}`}
                          onClick={() => openDraftInEditor(draft, true)}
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
                        className="min-h-12 text-[11px]"
                      />
                    </li>
                  );
                })}
              </ul>
            )}

            <section aria-label={t("capture.destination.title")} className="space-y-1.5 border-t border-subtle pt-2">
              <h2 className="text-[10px] font-semibold uppercase tracking-wide text-muted">
                {t("capture.destination.title")}
              </h2>
              <label htmlFor="capture-project" className="block text-[11px] font-medium text-secondary">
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
                <p className="text-[11px] text-muted">{t("capture.destination.noProjects")}</p>
              ) : null}
              <label htmlFor="capture-task-id" className="block text-[11px] font-medium text-secondary">
                {t("capture.destination.task")}
              </label>
              <Input
                id="capture-task-id"
                value={taskIdInput}
                placeholder={t("capture.destination.taskPlaceholder")}
                onChange={(event) => handleTaskIdChange(event.target.value)}
                spellCheck={false}
                autoComplete="off"
              />
              <p className="text-[10px] leading-snug text-muted">{t("capture.destination.taskHint")}</p>
            </section>

            <section aria-label={t("capture.submit.title")} className="space-y-1.5 border-t border-subtle pt-2">
              <div className="flex items-center justify-between gap-1">
                <h2 className="text-[10px] font-semibold uppercase tracking-wide text-muted">
                  {t("capture.submit.title")}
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
                  disabled={!workingDraft || saveBusy}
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
                  disabled={!workingDraft || submitBusy}
                  onClick={() => void handleSubmit()}
                  data-testid="capture-submit"
                >
                  {submitBusy ? (
                    <Loader2 className="size-3 animate-spin" aria-hidden="true" />
                  ) : (
                    <Send className="size-3" aria-hidden="true" />
                  )}
                  {submitBusy ? t("capture.submit.saving") : t("capture.submit.button")}
                </Button>
              </div>
              {saveError ? (
                <p role="alert" className="text-[11px] text-danger">
                  {captureErrorLabel(t, saveError)}
                </p>
              ) : null}
              {submitError ? (
                <p role="alert" data-testid="capture-submit-error" className="text-[11px] text-danger">
                  {captureErrorLabel(t, submitError)}
                </p>
              ) : null}
              {statusError && statusDraft?.upload_state === "failed" ? (
                <p role="alert" data-testid="capture-status-error" className="text-[11px] text-danger">
                  {captureErrorLabel(t, statusError)}
                </p>
              ) : null}
              {statusDraft?.upload_state === "queued" && waiting === "offline" ? (
                <p className="text-[11px] text-warning">{t("capture.status.offlineBanner")}</p>
              ) : null}
              {statusDraft?.upload_state === "queued" && waiting === "auth" ? (
                <p className="text-[11px] text-warning">{t("capture.status.authBanner")}</p>
              ) : null}
              {statusDraft?.upload_state === "uploaded" ? (
                <p className="text-[11px] text-muted">{t("capture.submit.uploadedWarning")}</p>
              ) : null}
            </section>

            {receipt ? (
              <section
                aria-label={t("capture.submit.receipt")}
                data-testid="capture-receipt"
                className="space-y-2 rounded-sm border border-success-border bg-success-bg p-2 text-xs"
              >
                <div className="flex items-center gap-1.5">
                  <Badge variant="success">{t("capture.submit.receipt")}</Badge>
                  {receipt.round_number !== null ? (
                    <span className="text-[11px] text-secondary">
                      {t("capture.submit.roundNumber", { number: receipt.round_number })}
                    </span>
                  ) : null}
                </div>
                <dl className="grid grid-cols-[auto_1fr] gap-x-2 gap-y-0.5 text-[11px]">
                  <dt className="text-muted">{t("capture.submit.captureId")}</dt>
                  <dd className="truncate font-mono text-primary" data-testid="capture-receipt-capture">
                    {receipt.capture_id}
                  </dd>
                  <dt className="text-muted">{t("capture.submit.roundId")}</dt>
                  <dd className="truncate font-mono text-primary" data-testid="capture-receipt-round">
                    {receipt.round_id}
                  </dd>
                  {receipt.submitted_at ? (
                    <>
                      <dt className="text-muted">{t("capture.draft.updated", { when: "" })}</dt>
                      <dd className="text-secondary">{formatDate(receipt.submitted_at)}</dd>
                    </>
                  ) : null}
                </dl>
                {onOpenHub ? (
                  <Button variant="secondary" size="xs" onClick={onOpenHub}>
                    {t("capture.submit.openHub")}
                  </Button>
                ) : null}

                <div className="space-y-1.5 border-t border-success-border pt-2">
                  <h3 className="text-[11px] font-semibold text-primary">
                    {t("capture.receipt.createTaskTitle")}
                  </h3>
                  <label htmlFor="capture-task-title" className="sr-only">
                    {t("capture.receipt.taskTitle")}
                  </label>
                  <Input
                    id="capture-task-title"
                    value={taskTitle}
                    placeholder={t("capture.receipt.taskTitlePlaceholder")}
                    onChange={(event) => setTaskTitle(event.target.value)}
                  />
                  <Button
                    variant="primary"
                    size="xs"
                    disabled={taskActionBusy !== null}
                    onClick={() => void handleCreateTask()}
                  >
                    {taskActionBusy === "create" ? (
                      <Loader2 className="size-3 animate-spin" aria-hidden="true" />
                    ) : (
                      <Send className="size-3" aria-hidden="true" />
                    )}
                    {taskActionBusy === "create"
                      ? t("capture.receipt.createTaskWorking")
                      : t("capture.receipt.createTask")}
                  </Button>
                </div>

                <div className="space-y-1.5 border-t border-success-border pt-2">
                  <h3 className="text-[11px] font-semibold text-primary">
                    {t("capture.receipt.attachTitle")}
                  </h3>
                  <label htmlFor="capture-attach-task" className="sr-only">
                    {t("capture.receipt.taskId")}
                  </label>
                  <Input
                    id="capture-attach-task"
                    value={attachTaskId}
                    placeholder={t("capture.receipt.taskIdPlaceholder")}
                    onChange={(event) => setAttachTaskId(event.target.value)}
                    spellCheck={false}
                    autoComplete="off"
                  />
                  <Button
                    variant="secondary"
                    size="xs"
                    disabled={taskActionBusy !== null}
                    onClick={() => void handleAttachCapture()}
                  >
                    {taskActionBusy === "attach" ? (
                      <Loader2 className="size-3 animate-spin" aria-hidden="true" />
                    ) : null}
                    {taskActionBusy === "attach"
                      ? t("capture.receipt.attachWorking")
                      : t("capture.receipt.attach")}
                  </Button>
                </div>
                {taskActionError ? (
                  <p role="alert" data-testid="capture-task-action-error" className="text-[11px] text-danger">
                    {captureErrorLabel(t, taskActionError)}
                  </p>
                ) : null}
                {taskActionResult ? (
                  <div
                    role="status"
                    data-testid="capture-task-action-result"
                    className="space-y-1 rounded-sm border border-success-border bg-panel p-1.5 text-[11px] text-secondary"
                  >
                    <p className="font-medium text-primary">
                      {taskActionResult.kind === "create"
                        ? t("capture.receipt.createTaskDone")
                        : t("capture.receipt.attachDone")}
                    </p>
                    <p className="truncate font-mono text-primary">
                      {taskActionResult.receipt.task_id}
                    </p>
                    {taskActionResult.receipt.round_id ? (
                      <p className="truncate font-mono text-muted">
                        {taskActionResult.receipt.round_id}
                      </p>
                    ) : null}
                    {onOpenTask && selectedProjectId ? (
                      <Button
                        variant="secondary"
                        size="xs"
                        onClick={() =>
                          onOpenTask({
                            projectId: selectedProjectId,
                            taskId: taskActionResult.receipt.task_id,
                          })
                        }
                      >
                        {t("capture.receipt.openTask")}
                      </Button>
                    ) : null}
                  </div>
                ) : null}
              </section>
            ) : null}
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
              className="font-mono text-[10px]"
            />
          ) : (
            <Textarea
              aria-label={t("capture.offline.bundleJson")}
              data-testid="capture-offline-import-json"
              value={bundleImportText}
              placeholder={t("capture.offline.importPlaceholder")}
              rows={12}
              onChange={(event) => setBundleImportText(event.target.value)}
              className="font-mono text-[10px]"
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
