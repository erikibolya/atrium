/**
 * Background service-worker message router. Chrome APIs are injected through RouterDeps so the
 * whole flow (capture -> draft -> overlay -> notes -> redacted upload -> offline queue -> task
 * intake -> offline export/import) is unit-testable under Node with fakes.
 */
import {
  CaptureValidationError,
  assertValidDraft,
  isUuidV7,
  newUuidV7,
  type Annotation,
  type Viewport,
} from "@atrium/annotations";
import {
  NotFoundError,
  createDraftFromCapture,
  draftToUploadMetadata,
  replaceDraftAnnotations,
  setDraftDestination,
  setDraftSummary,
  updateAnnotationNote,
} from "./annotation-bridge.ts";
import {
  ApiError,
  AtriumApi,
  isRetryableApiError,
  type SubmitCaptureResult,
  type TaskSummary,
} from "./api.ts";
import {
  RecordingError,
  RecordingManager,
} from "../background/recording.ts";
import {
  allRecordingItems,
  attachExportMedia,
  deleteRecordingItem,
  loadRecordingItem,
  loadRecordingStore,
  persistRecordingStore,
  recordingItemBlob,
  recordingItemToUploadMetadata,
  redactRecordingItemForUpload,
  removeRecordingItem,
  replaceRecordingAnnotations,
  saveRecordingItem,
  setActiveRecordingItem,
  setRecordingDestination,
  setRecordingSummary,
  updateRecordingAnnotationNote,
  clearRecordingStore,
  type RecordingDraftLike,
} from "./recording-drafts.ts";
import { traceDocumentToJson } from "../background/recording-trace.ts";
import {
  ConfigError,
  MAX_CACHED_PROJECTS,
  disconnectConfig,
  loadConfig,
  normalizeServerUrl,
  setConnectionState,
  validatePat,
  validatePatProfile,
  type ConnectionConfig,
  type ConnectionProfile,
  type ProjectOption,
} from "./config.ts";
import {
  clearAllDrafts,
  deleteDraft,
  loadDraft,
  loadDraftStore,
  saveDraft,
  setActiveDraft,
} from "./drafts.ts";
import {
  MSG,
  errorResponse,
  isRecord,
  isRuntimeMessage,
  okResponse,
  type MessageResponse,
} from "./messages.ts";
import {
  OfflineBundleError,
  appendReceipt,
  dueQueueItems,
  enqueueDraft,
  exportOfflineBundle,
  importOfflineBundle,
  loadQueueStore,
  loadReceiptStore,
  persistQueueStore,
  queueItemForDraft,
  recordUploadFailure,
  removeQueueItem,
  retryQueueItem,
  updateReceiptTask,
  uploadScope,
  type UploadReceipt,
} from "./offline.ts";
import { parsePngDataUrl, pngDataUrlToBlob, type PngInfo } from "./png.ts";
import { redactDraftForUpload, redactJsonValue, redactSecrets } from "./redaction.ts";
import type { StorageAreaLike } from "./storage.ts";

export const ACTIVE_SESSION_KEY = "atrium.active.v1";

export interface ActiveCaptureSession {
  schema_version: 1;
  draft_id: string;
  tab_id: number;
}

export interface RouterTab {
  id?: number;
  windowId?: number;
  url?: string;
  title?: string;
}

export interface RouterDeps {
  storage: StorageAreaLike;
  sessionStorage?: StorageAreaLike;
  now?: () => Date;
  newId?: () => string;
  fetchImpl?: typeof fetch;
  version?: string;
  getActiveTab(tabId?: number): Promise<RouterTab>;
  captureVisibleTab(windowId: number): Promise<string>;
  readViewport(tabId: number): Promise<Viewport>;
  injectOverlayHost(tabId: number): Promise<void>;
  sendToTab(tabId: number, message: unknown): Promise<void>;
  /** P5-04 recording/video/trace orchestrator (Chrome APIs injected into it). */
  recording?: RecordingManager;
}

export class RouterError extends Error {
  readonly code: string;
  readonly status: number | undefined;
  readonly details: unknown;

  constructor(code: string, message: string, options: { status?: number; details?: unknown } = {}) {
    super(message);
    this.name = "RouterError";
    this.code = code;
    this.status = options.status;
    this.details = options.details;
  }
}

export interface Router {
  handleMessage(message: unknown): Promise<MessageResponse>;
}

export function isCapturableUrl(url: unknown): boolean {
  return typeof url === "string" && /^https?:\/\//i.test(url);
}

function sanitizeViewport(raw: unknown, fallback: { width: number; height: number }): Viewport {
  if (isRecord(raw)) {
    const { width, height, device_scale_factor, scroll_x, scroll_y } = raw;
    if (
      typeof width === "number" &&
      Number.isInteger(width) &&
      width > 0 &&
      typeof height === "number" &&
      Number.isInteger(height) &&
      height > 0 &&
      typeof device_scale_factor === "number" &&
      Number.isFinite(device_scale_factor) &&
      device_scale_factor > 0 &&
      typeof scroll_x === "number" &&
      Number.isFinite(scroll_x) &&
      typeof scroll_y === "number" &&
      Number.isFinite(scroll_y)
    ) {
      return { width, height, device_scale_factor, scroll_x, scroll_y };
    }
  }
  return {
    width: fallback.width,
    height: fallback.height,
    device_scale_factor: 1,
    scroll_x: 0,
    scroll_y: 0,
  };
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : "Unexpected error.";
}

function projectOption(raw: {
  id: string;
  name?: string;
  slug?: string;
  role?: string | null;
  status?: string | null;
}): ProjectOption {
  return {
    id: raw.id,
    name: raw.name?.trim() || raw.slug?.trim() || raw.id,
    ...(raw.slug ? { slug: raw.slug } : {}),
    role: typeof raw.role === "string" && raw.role ? raw.role : null,
    ...(raw.status ? { status: raw.status } : {}),
  };
}

function profileFromAuth(auth: {
  account_id: string | null;
  display_name: string | null;
  email: string | null;
  scopes: string[];
  read_only: boolean;
}): ConnectionProfile {
  return {
    account_id: auth.account_id,
    display_name: auth.display_name,
    email: auth.email,
    scopes: [...auth.scopes],
    read_only: auth.read_only,
  };
}

function mapConfigError(error: unknown): never {
  if (error instanceof ConfigError) {
    const status = ["not_pat", "read_only_token", "admin_token", "missing_capture_scope", "unscoped_token"].includes(error.code)
      ? 403
      : 422;
    throw new RouterError(error.code, error.message, { status });
  }
  throw error;
}

function isAllowedProjectId(config: ConnectionConfig, projectId: string): boolean {
  if (config.projects.length === 0) return true;
  return config.projects.some((project) => project.id === projectId);
}

export function createRouter(deps: RouterDeps): Router {
  const now = (): Date => deps.now?.() ?? new Date();
  const newId = (): string => deps.newId?.() ?? newUuidV7(now().getTime());

  async function loadActiveSession(): Promise<ActiveCaptureSession | null> {
    if (!deps.sessionStorage) return null;
    const stored = await deps.sessionStorage.get(ACTIVE_SESSION_KEY);
    const raw = stored[ACTIVE_SESSION_KEY];
    if (!isRecord(raw)) return null;
    if (raw.schema_version !== 1) return null;
    if (typeof raw.draft_id !== "string" || typeof raw.tab_id !== "number") return null;
    return { schema_version: 1, draft_id: raw.draft_id, tab_id: raw.tab_id };
  }

  async function saveActiveSession(draftId: string, tabId: number): Promise<void> {
    if (!deps.sessionStorage) return;
    const session: ActiveCaptureSession = {
      schema_version: 1,
      draft_id: draftId,
      tab_id: tabId,
    };
    await deps.sessionStorage.set({ [ACTIVE_SESSION_KEY]: session });
  }

  async function clearActiveSession(): Promise<void> {
    if (!deps.sessionStorage?.remove) return;
    try {
      await deps.sessionStorage.remove(ACTIVE_SESSION_KEY);
    } catch {
      // best effort
    }
  }

  async function tryOpenOverlay(tabId: number, draftId: string): Promise<boolean> {
    try {
      await deps.injectOverlayHost(tabId);
      await deps.sendToTab(tabId, { type: MSG.hostOpen, draftId });
      return true;
    } catch {
      return false;
    }
  }

  async function closeOverlayForSession(draftId?: string): Promise<boolean> {
    const session = await loadActiveSession();
    if (!session || (draftId !== undefined && session.draft_id !== draftId)) return false;
    try {
      await deps.sendToTab(session.tab_id, {
        type: MSG.hostClose,
        draftId: session.draft_id,
      });
    } catch {
      // tab/overlay may already be gone
    }
    await clearActiveSession();
    return true;
  }

  function requireDraftId(raw: Record<string, unknown>): string {
    if (typeof raw.draftId !== "string" || raw.draftId === "") {
      throw new RouterError("malformed_request", "draftId is required.", { status: 400 });
    }
    return raw.draftId;
  }

  async function requireConnectedConfig(): Promise<ConnectionConfig> {
    const config = await loadConfig(deps.storage);
    if (!config.token) {
      throw new RouterError("not_connected", "Connect Atrium in the side panel before sending.", {
        status: 400,
      });
    }
    if (!config.connected) {
      throw new RouterError(
        "not_connected",
        "The Atrium connection is not verified; connect in the side panel first.",
        { status: 400 },
      );
    }
    return config;
  }

  function apiFor(config: ConnectionConfig): AtriumApi {
    return new AtriumApi({
      serverUrl: config.server_url,
      token: config.token,
      fetchImpl: deps.fetchImpl,
      newId,
    });
  }

  // ------------------------------------------------------------------ capture + drafts

  async function handleCapture(): Promise<MessageResponse> {
    const tab = await deps.getActiveTab();
    if (typeof tab.id !== "number" || typeof tab.windowId !== "number") {
      throw new RouterError("no_active_tab", "No active tab is available.");
    }
    if (!isCapturableUrl(tab.url)) {
      throw new RouterError(
        "unsupported_page",
        "This page cannot be captured; open an http(s) page.",
      );
    }
    let imageDataUrl: string;
    try {
      imageDataUrl = await deps.captureVisibleTab(tab.windowId);
    } catch {
      throw new RouterError(
        "capture_unavailable",
        "Could not capture this tab. Click the Atrium Capture toolbar icon on the tab, then try again.",
      );
    }
    let png: PngInfo;
    try {
      png = parsePngDataUrl(imageDataUrl);
    } catch {
      throw new RouterError("capture_failed", "The browser returned an unreadable screenshot.");
    }
    let viewportRaw: unknown = null;
    try {
      viewportRaw = await deps.readViewport(tab.id);
    } catch {
      viewportRaw = null;
    }
    const when = now();
    const draftId = deps.newId?.() ?? newUuidV7(when.getTime());
    const draft = createDraftFromCapture({
      draftId,
      now: when,
      viewport: sanitizeViewport(viewportRaw, png),
      media: {
        mime: png.mime,
        size_bytes: png.size_bytes,
        width: png.width,
        height: png.height,
      },
      url: tab.url ?? "",
      page_title: tab.title ?? "",
      image_data_url: imageDataUrl,
    });
    try {
      await saveDraft(draft, { activate: true }, deps.storage);
    } catch {
      throw new RouterError(
        "storage_full",
        "Local draft storage is full. Discard an old draft and try again.",
      );
    }
    const overlayOpen = await tryOpenOverlay(tab.id, draft.draft_id);
    if (overlayOpen) await saveActiveSession(draft.draft_id, tab.id);
    else await clearActiveSession();
    return okResponse({ draft, overlayOpen });
  }

  async function handleReopen(raw: Record<string, unknown>): Promise<MessageResponse> {
    const draftId = requireDraftId(raw);
    const draft = await loadDraft(draftId, deps.storage);
    if (!draft) throw new RouterError("not_found", "Draft not found.", { status: 404 });
    const tab = await deps.getActiveTab();
    if (typeof tab.id !== "number") {
      throw new RouterError("no_active_tab", "No active tab is available.");
    }
    if (!isCapturableUrl(tab.url)) {
      throw new RouterError(
        "unsupported_page",
        "Open the captured http(s) page in the active tab to edit the overlay.",
      );
    }
    const overlayOpen = await tryOpenOverlay(tab.id, draft.draft_id);
    if (!overlayOpen) {
      throw new RouterError(
        "overlay_unavailable",
        "The page overlay could not be opened on this tab.",
      );
    }
    await saveActiveSession(draft.draft_id, tab.id);
    return okResponse({ draft, overlayOpen: true });
  }

  async function handleDraftSetAnnotations(raw: Record<string, unknown>): Promise<MessageResponse> {
    const draftId = requireDraftId(raw);
    const draft = await loadDraft(draftId, deps.storage);
    if (!draft) throw new RouterError("not_found", "Draft not found.", { status: 404 });
    const updated = replaceDraftAnnotations(draft, raw.annotations as Annotation[], now());
    await saveDraft(updated, { activate: true }, deps.storage);
    return okResponse({ draft: updated });
  }

  async function handleDraftUpdateNote(raw: Record<string, unknown>): Promise<MessageResponse> {
    const draftId = requireDraftId(raw);
    if (typeof raw.annotationId !== "string" || typeof raw.note !== "string") {
      throw new RouterError("malformed_request", "annotationId and note are required.", {
        status: 400,
      });
    }
    const draft = await loadDraft(draftId, deps.storage);
    if (!draft) throw new RouterError("not_found", "Draft not found.", { status: 404 });
    const updated = updateAnnotationNote(draft, raw.annotationId, raw.note, now());
    await saveDraft(updated, { activate: true }, deps.storage);
    return okResponse({ draft: updated });
  }

  async function handleDraftSetSummary(raw: Record<string, unknown>): Promise<MessageResponse> {
    const draftId = requireDraftId(raw);
    if (typeof raw.summary !== "string") {
      throw new RouterError("malformed_request", "summary is required.", { status: 400 });
    }
    const draft = await loadDraft(draftId, deps.storage);
    if (!draft) throw new RouterError("not_found", "Draft not found.", { status: 404 });
    const updated = setDraftSummary(draft, raw.summary, now());
    await saveDraft(updated, { activate: true }, deps.storage);
    return okResponse({ draft: updated });
  }

  async function removeDraftEverywhere(draftId: string): Promise<void> {
    await deleteDraft(draftId, deps.storage);
    try {
      const queue = await loadQueueStore(deps.storage);
      if (queueItemForDraft(queue, draftId)) {
        await persistQueueStore(removeQueueItem(queue, draftId), deps.storage);
      }
    } catch {
      // queue cleanup is best effort
    }
    await closeOverlayForSession(draftId);
  }

  async function handleDraftDelete(raw: Record<string, unknown>): Promise<MessageResponse> {
    const draftId = requireDraftId(raw);
    await removeDraftEverywhere(draftId);
    const store = await loadDraftStore(deps.storage);
    return okResponse({ store });
  }

  async function handleDraftSetActive(raw: Record<string, unknown>): Promise<MessageResponse> {
    const draftId = requireDraftId(raw);
    let store;
    try {
      store = await setActiveDraft(draftId, deps.storage);
    } catch {
      throw new RouterError("not_found", "Draft not found.", { status: 404 });
    }
    return okResponse({ store });
  }

  async function handleDraftSetDestination(raw: Record<string, unknown>): Promise<MessageResponse> {
    const draftId = requireDraftId(raw);
    const draft = await loadDraft(draftId, deps.storage);
    if (!draft) throw new RouterError("not_found", "Draft not found.", { status: 404 });
    const destination: { project_id?: string | null; task_id?: string | null } = {};
    if ("projectId" in raw) {
      if (raw.projectId !== null && typeof raw.projectId !== "string") {
        throw new RouterError("malformed_request", "projectId must be a string or null.", { status: 400 });
      }
      if (typeof raw.projectId === "string" && raw.projectId.trim()) {
        const projectId = raw.projectId.trim();
        const config = await loadConfig(deps.storage);
        if (!isAllowedProjectId(config, projectId)) {
          throw new RouterError("validation_failed", "Project is not available to this connection.", {
            status: 422,
          });
        }
        if (config.projects.length === 0 && !config.connected) {
          // Allow binding drafts before connecting only when the value is a canonical UUIDv7.
          if (!isUuidV7(projectId)) {
            throw new RouterError("validation_failed", "projectId must be a UUIDv7.", { status: 422 });
          }
        }
        destination.project_id = projectId;
      } else {
        destination.project_id = null;
      }
    }
    if ("taskId" in raw) {
      if (raw.taskId !== null && typeof raw.taskId !== "string") {
        throw new RouterError("malformed_request", "taskId must be a string or null.", { status: 400 });
      }
      const taskId = typeof raw.taskId === "string" ? raw.taskId.trim() : "";
      if (taskId && !isUuidV7(taskId)) {
        throw new RouterError("validation_failed", "taskId must be a UUIDv7.", { status: 422 });
      }
      destination.task_id = taskId || null;
    }
    const updated = setDraftDestination(draft, destination, now());
    await saveDraft(updated, { activate: true }, deps.storage);
    return okResponse({ draft: updated });
  }

  async function handleDraftClearAll(): Promise<MessageResponse> {
    const session = await loadActiveSession();
    if (session) await closeOverlayForSession(session.draft_id);
    const store = await clearAllDrafts(deps.storage);
    try {
      const recordingStore = await loadRecordingStore(deps.storage);
      for (const item of allRecordingItems(recordingStore)) {
        try {
          await deps.recording?.mediaStore.delete(item.draft_id);
        } catch {
          // best effort
        }
      }
      await clearRecordingStore(deps.storage);
      await deps.recording?.cancelRecording().catch(() => {});
    } catch {
      // recording cleanup is best effort for screenshot-only stores
    }
    try {
      await persistQueueStore({ schema_version: 1, items: [] }, deps.storage);
    } catch {
      // best effort
    }
    return okResponse({ store });
  }

  async function handleDraftExportBundle(): Promise<MessageResponse> {
    const draftStore = await loadDraftStore(deps.storage);
    let recordingStore;
    try {
      recordingStore = await loadRecordingStore(deps.storage);
    } catch {
      recordingStore = { schema_version: 1 as const, active_id: null, recordings: [], traces: [] };
    }
    const recordings: RecordingDraftLike[] = [];
    for (const item of allRecordingItems(recordingStore)) {
      recordings.push(
        await attachExportMedia(item, deps.recording?.mediaStore ?? null, 2 * 1024 * 1024),
      );
    }
    const exported = await exportOfflineBundle(deps.storage, {
      now: now(),
      version: deps.version ?? "0.1.0",
      drafts: draftStore.drafts,
      recordings,
    });
    return okResponse({
      filename: exported.filename,
      json: exported.json,
      count: draftStore.drafts.length + recordings.length,
    });
  }

  async function handleDraftImportBundle(raw: Record<string, unknown>): Promise<MessageResponse> {
    if (typeof raw.json !== "string" || !raw.json.trim()) {
      throw new RouterError("invalid_bundle", "Offline bundle JSON is required.", { status: 422 });
    }
    try {
      const imported = await importOfflineBundle(raw.json, deps.storage);
      return okResponse({
        store: imported.store,
        imported_count: imported.imported_count,
        imported_recordings_count: imported.imported_recordings_count,
      });
    } catch (error) {
      if (error instanceof OfflineBundleError) {
        throw new RouterError("invalid_bundle", error.message, { status: 422 });
      }
      throw error;
    }
  }

  // ------------------------------------------------------------------ connection + API

  async function handleApiTestConnection(raw: Record<string, unknown>): Promise<MessageResponse> {
    const saved = await loadConfig(deps.storage);
    const useSaved = raw.token === undefined && raw.server_url === undefined;
    const serverUrl = (() => {
      try {
        return normalizeServerUrl(
          raw.server_url !== undefined ? raw.server_url : saved.server_url,
        );
      } catch (error) {
        mapConfigError(error);
      }
    })();
    const token = (() => {
      try {
        return validatePat(raw.token !== undefined ? raw.token : saved.token);
      } catch (error) {
        mapConfigError(error);
      }
    })();
    const api = new AtriumApi({ serverUrl, token, fetchImpl: deps.fetchImpl, newId });
    const result = await api.testConnection();
    try {
      validatePatProfile({
        kind: result.auth.kind,
        read_only: result.auth.read_only,
        scopes: result.auth.scopes,
      });
    } catch (error) {
      if (useSaved) {
        // Never keep a non-compliant token (read-only/admin/unscoped) stored locally.
        try {
          await disconnectConfig(deps.storage);
        } catch {
          // best effort
        }
      }
      mapConfigError(error);
    }
    const projects = result.projects
      .slice(0, MAX_CACHED_PROJECTS)
      .map((project) => projectOption(project));
    const profile = profileFromAuth(result.auth);
    if (useSaved) {
      const existingProject = saved.project_id && projects.some((p) => p.id === saved.project_id)
        ? saved.project_id
        : (projects[0]?.id ?? null);
      await setConnectionState(
        {
          connected: true,
          connected_at: now().toISOString(),
          project_id: existingProject,
          profile,
          projects,
        },
        deps.storage,
      );
    }
    return okResponse({
      result: {
        ok: true as const,
        server_time: result.server_time,
        auth: result.auth,
        projects,
        profile,
      },
    });
  }

  async function handleApiListTasks(raw: Record<string, unknown>): Promise<MessageResponse> {
    const config = await requireConnectedConfig();
    const projectId =
      typeof raw.projectId === "string" && raw.projectId.trim()
        ? raw.projectId.trim()
        : config.project_id;
    if (!projectId) {
      throw new RouterError("project_required", "No project is selected for this connection.", {
        status: 422,
      });
    }
    if (!isAllowedProjectId(config, projectId)) {
      throw new RouterError("validation_failed", "Project is not available to this connection.", {
        status: 422,
      });
    }
    const api = apiFor(config);
    try {
      const tasks: TaskSummary[] = await api.listTasks(projectId);
      return okResponse({ tasks });
    } catch (error) {
      if (error instanceof ApiError) {
        if (error.status === 404 || error.status === 405 || error.status === 403 || error.status === 501) {
          throw new RouterError("tasks_unavailable", "Tasks are unavailable for this project.", {
            status: error.status,
            details: { upstream_code: error.code },
          });
        }
      }
      throw error;
    }
  }

  async function conversationReceipt(raw: Record<string, unknown>, config: ConnectionConfig) {
    const scope = uploadScope(config.server_url, config.profile?.account_id ?? null);
    const store = await loadReceiptStore(deps.storage);
    const receipt = store.receipts.find(item => item.capture_id === raw.captureId && item.project_id === raw.projectId && item.server_origin === scope.server_origin);
    if (!receipt || config.project_id !== receipt.project_id || raw.accountId !== config.profile?.account_id) throw new RouterError("not_found", "Receipt unavailable.", { status: 404 });
    return receipt;
  }

  async function handleConversation(raw: Record<string, unknown>): Promise<MessageResponse> {
    const config = await requireConnectedConfig();
    const receipt = await conversationReceipt(raw, config);
    const request = raw.request;
    let body;
    if (request !== undefined) {
      if (!isRecord(request) || typeof request.question !== "string" || typeof request.request_id !== "string" || typeof request.draft !== "boolean" ||
          request.question !== redactSecrets(request.question, [config.token])) throw new RouterError("validation_failed", "Check question.", { status: 422 });
      body = { request_id: request.request_id, question: request.question, draft: request.draft };
    }
    const view = await apiFor(config).conversation(receipt.project_id, receipt.capture_id, body);
    return okResponse({ view });
  }

  async function handleApiCreateTaskFromCapture(raw: Record<string, unknown>): Promise<MessageResponse> {
    const config = await requireConnectedConfig();
    if (typeof raw.captureId !== "string" || !isUuidV7(raw.captureId.trim())) {
      throw new RouterError("validation_failed", "A valid captureId is required.", { status: 422 });
    }
    const captureId = raw.captureId.trim();
    if (typeof raw.title !== "string" || !raw.title.trim()) {
      throw new RouterError("validation_failed", "A task title is required.", { status: 422 });
    }
    const title = raw.title.trim().slice(0, 200);
    const description =
      typeof raw.description === "string" && raw.description.trim()
        ? redactSecrets(raw.description).slice(0, 8000)
        : undefined;
    const api = apiFor(config);
    const value = raw.approvedDraft;
    let approved;
    if (value !== undefined) {
      await conversationReceipt(raw, config);
      if (!isRecord(value) || typeof value.turn_id !== "string" || !isUuidV7(value.turn_id) ||
          typeof value.documentation !== "string" || typeof value.acceptance_criteria !== "string" ||
          [value.documentation, value.acceptance_criteria].some(text => !text.trim() || text !== redactSecrets(text, [config.token]))) {
        throw new RouterError("validation_failed", "Check documentation.", { status: 422 });
      }
      approved = { turn_id: value.turn_id, documentation: value.documentation, acceptance_criteria: value.acceptance_criteria };
    }
    const result = await api.createTaskFromCapture(captureId, {
      ...(approved ? { approved_draft: approved } : {}),
      title,
      ...(description ? { description } : {}),
    });
    try {
      await updateReceiptTaskSafe(captureId, { task_id: result.task_id, task_title: result.task_title });
    } catch {
      // receipt update is best effort
    }
    return okResponse({ result });
  }

  async function updateReceiptTaskSafe(
    captureId: string,
    task: { task_id: string; task_title: string },
  ): Promise<void> {
    await updateReceiptTask(captureId, task, deps.storage);
  }

  async function handleApiAttachCapture(raw: Record<string, unknown>): Promise<MessageResponse> {
    const config = await requireConnectedConfig();
    if (typeof raw.captureId !== "string" || !isUuidV7(raw.captureId.trim())) {
      throw new RouterError("validation_failed", "A valid captureId is required.", { status: 422 });
    }
    if (typeof raw.taskId !== "string" || !isUuidV7(raw.taskId.trim())) {
      throw new RouterError("validation_failed", "A valid taskId is required.", { status: 422 });
    }
    const summary =
      typeof raw.summary === "string" && raw.summary.trim()
        ? redactSecrets(raw.summary.trim()).slice(0, 4000)
        : undefined;
    const api = apiFor(config);
    const result = await api.attachCaptureToTask(raw.captureId.trim(), {
      task_id: raw.taskId.trim(),
      ...(summary ? { summary } : {}),
    });
    const title =
      typeof raw.taskTitle === "string" && raw.taskTitle.trim()
        ? raw.taskTitle.trim()
        : raw.taskId.trim();
    try {
      await updateReceiptTaskSafe(raw.captureId.trim(), { task_id: raw.taskId.trim(), task_title: title });
    } catch {
      // receipt update is best effort
    }
    return okResponse({ result });
  }

  async function uploadDraft(
    draftId: string,
    raw: { projectId?: string; taskId?: string | null },
  ): Promise<{ result: SubmitCaptureResult; receipt: UploadReceipt }> {
    const config = await requireConnectedConfig();
    const projectId =
      typeof raw.projectId === "string" && raw.projectId.trim()
        ? raw.projectId.trim()
        : config.project_id;
    if (!projectId) {
      throw new RouterError(
        "project_required",
        "No project is selected for this connection. Reconnect to Atrium to pick a project.",
        { status: 422 },
      );
    }
    if (!isAllowedProjectId(config, projectId)) {
      throw new RouterError("validation_failed", "Project is not available to this connection.", {
        status: 422,
      });
    }
    const draft = await loadDraft(draftId, deps.storage);
    if (!draft) throw new RouterError("not_found", "Draft not found.", { status: 404 });

    let resolvedTaskId: string | null | undefined;
    if ("taskId" in raw) {
      if (raw.taskId === null || raw.taskId === "") resolvedTaskId = null;
      else if (typeof raw.taskId === "string" && isUuidV7(raw.taskId.trim())) resolvedTaskId = raw.taskId.trim();
      else {
        throw new RouterError("validation_failed", "taskId must be a UUIDv7.", { status: 422 });
      }
    } else {
      resolvedTaskId = draft.task_id;
    }

    // Build metadata before queuing: invalid drafts fail fast without entering the queue.
    const metadata = draftToUploadMetadata(draft, {
      ...(resolvedTaskId !== undefined ? { task_id: resolvedTaskId } : {}),
    });
    const imageBlob = pngDataUrlToBlob(draft.image_data_url);

    const scope = uploadScope(config.server_url, config.profile?.account_id ?? null);
    let queue = await loadQueueStore(deps.storage);
    let queueItem = queueItemForDraft(queue, draftId);
    if (
      !queueItem ||
      queueItem.server_origin !== scope.server_origin ||
      queueItem.account_id !== scope.account_id
    ) {
      // Logical separation: never reuse an idempotency key/scope bound to another server/account.
      queue = enqueueDraft(removeQueueItem(queue, draftId), draft, {
        projectId,
        serverUrl: config.server_url,
        accountId: config.profile?.account_id ?? null,
        now: now(),
      });
      queueItem = queueItemForDraft(queue, draftId);
      await persistQueueStore(queue, deps.storage);
    }
    if (!queueItem) {
      throw new RouterError("failed", "Could not queue the capture for upload.");
    }

    const api = apiFor(config);
    try {
      const result = await api.submitCapture({
        projectId,
        submission: metadata,
        imageBlob,
        idempotencyKey: queueItem.idempotency_key,
      });
      const latestQueue = await loadQueueStore(deps.storage);
      await persistQueueStore(removeQueueItem(latestQueue, draftId), deps.storage);
      await deleteDraft(draftId, deps.storage);
      await closeOverlayForSession(draftId);
      const safeDraft = redactDraftForUpload(draft);
      const receipt: UploadReceipt = {
        schema_version: 1,
        draft_id: draftId,
        capture_id: result.capture_id,
        round_id: result.round_id,
        project_id: projectId,
        server_origin: scope.server_origin,
        page_title: safeDraft.page_title,
        url: safeDraft.url,
        created_at: now().toISOString(),
        ...(resolvedTaskId ? { task_id: resolvedTaskId } : {}),
      };
      await appendReceipt(receipt, deps.storage);
      return { result, receipt };
    } catch (error) {
      const message = redactSecrets(errorMessage(error), [config.token]).slice(0, 500) || "Upload failed.";
      const retryable = isRetryableApiError(error);
      const retryAfterMs = error instanceof ApiError ? error.retryAfterMs : null;
      const latestQueue = await loadQueueStore(deps.storage);
      if (queueItemForDraft(latestQueue, draftId)) {
        await persistQueueStore(
          recordUploadFailure(latestQueue, draftId, {
            retryable,
            error: message,
            retryAfterMs,
            now: now(),
          }),
          deps.storage,
        );
      }
      try {
        const safe = redactDraftForUpload(draft);
        if (retryable) {
          const { last_error: _drop, ...rest } = safe;
          const updated = assertValidDraft({ ...rest, upload_state: "local" });
          await saveDraft(updated, { activate: false }, deps.storage);
        } else {
          const updated = assertValidDraft({
            ...safe,
            upload_state: "failed",
            last_error: message,
          });
          await saveDraft(updated, { activate: false }, deps.storage);
        }
      } catch {
        // Draft persistence is best effort; the original error is still returned.
      }
      throw error;
    }
  }

  async function uploadAnyDraft(
    draftId: string,
    raw: { projectId?: string; taskId?: string | null },
  ): Promise<{ result: SubmitCaptureResult; receipt: UploadReceipt }> {
    const screenshot = await loadDraft(draftId, deps.storage);
    if (screenshot) return uploadDraft(draftId, raw);
    if (deps.recording) {
      const recording = await loadRecordingItem(draftId, deps.storage);
      if (recording) return uploadRecordingDraft(draftId, recording, raw);
    }
    throw new RouterError("not_found", "Draft not found.", { status: 404 });
  }

  async function enforceUploadInitCaps(
    api: AtriumApi,
    projectId: string,
    draft: RecordingDraftLike,
    mediaBlob: Blob | undefined,
    traceBlob: Blob | undefined,
  ): Promise<void> {
    const declaredSize = draft.kind === "video" ? (mediaBlob?.size ?? draft.media.size_bytes) : (traceBlob?.size ?? 0);
    let limits: Record<string, unknown>;
    try {
      limits = await api.initUpload(projectId, {
        kind: draft.kind,
        source: "extension",
        ...(declaredSize > 0 ? { declared_size_bytes: declaredSize } : {}),
      });
    } catch (error) {
      if (error instanceof ApiError && [404, 405, 501].includes(error.status)) return;
      throw error;
    }
    const numberField = (key: string): number | null => {
      const value = limits[key];
      return typeof value === "number" && Number.isFinite(value) && value > 0 ? value : null;
    };
    if (draft.kind === "video") {
      const maxMedia = numberField("max_media_bytes_for_kind");
      if (maxMedia !== null && declaredSize > maxMedia) {
        throw new ApiError({
          status: 413,
          code: "payload_too_large",
          message: "Recording exceeds the server media size cap.",
          details: { max_bytes: maxMedia },
        });
      }
      const maxDuration = numberField("max_duration_ms");
      if (maxDuration !== null && draft.media.duration_ms > maxDuration) {
        throw new ApiError({
          status: 422,
          code: "validation_failed",
          message: "Recording exceeds the server duration cap.",
        });
      }
      const maxFps = numberField("max_fps");
      if (maxFps !== null && draft.media.fps > maxFps) {
        throw new ApiError({
          status: 422,
          code: "validation_failed",
          message: "Recording exceeds the server frame-rate cap.",
        });
      }
      const maxFrames = numberField("max_frame_count");
      if (maxFrames !== null && draft.media.frame_count > maxFrames) {
        throw new ApiError({
          status: 422,
          code: "validation_failed",
          message: "Recording exceeds the server frame cap.",
        });
      }
      const maxDimension = numberField("max_dimension");
      if (
        maxDimension !== null &&
        (draft.media.width > maxDimension || draft.media.height > maxDimension)
      ) {
        throw new ApiError({
          status: 422,
          code: "validation_failed",
          message: "Recording dimensions exceed the server cap.",
        });
      }
      const allowed = Array.isArray(limits.allowed_media_mimes)
        ? limits.allowed_media_mimes.filter((value): value is string => typeof value === "string")
        : [];
      if (allowed.length > 0 && !allowed.includes(draft.media.mime)) {
        throw new ApiError({
          status: 415,
          code: "unsupported_media_type",
          message: "Recording container is not accepted by the server.",
        });
      }
    } else {
      const maxTrace = numberField("max_trace_bytes");
      if (maxTrace !== null && declaredSize > maxTrace) {
        throw new ApiError({
          status: 413,
          code: "payload_too_large",
          message: "Trace exceeds the server trace size cap.",
          details: { max_bytes: maxTrace },
        });
      }
    }
  }

  async function uploadRecordingDraft(
    draftId: string,
    draft: RecordingDraftLike,
    raw: { projectId?: string; taskId?: string | null },
  ): Promise<{ result: SubmitCaptureResult; receipt: UploadReceipt }> {
    if (!deps.recording) {
      throw new RouterError("recording_unavailable", "Recording upload is unavailable.", { status: 422 });
    }
    const config = await requireConnectedConfig();
    const projectId =
      typeof raw.projectId === "string" && raw.projectId.trim()
        ? raw.projectId.trim()
        : config.project_id;
    if (!projectId) {
      throw new RouterError(
        "project_required",
        "No project is selected for this connection. Reconnect to Atrium to pick a project.",
        { status: 422 },
      );
    }
    if (!isAllowedProjectId(config, projectId)) {
      throw new RouterError("validation_failed", "Project is not available to this connection.", {
        status: 422,
      });
    }
    let resolvedTaskId: string | null | undefined;
    if ("taskId" in raw) {
      if (raw.taskId === null || raw.taskId === "") resolvedTaskId = null;
      else if (typeof raw.taskId === "string" && isUuidV7(raw.taskId.trim())) {
        resolvedTaskId = raw.taskId.trim();
      } else {
        throw new RouterError("validation_failed", "taskId must be a UUIDv7.", { status: 422 });
      }
    } else {
      resolvedTaskId = draft.task_id;
    }
    const metadata = recordingItemToUploadMetadata(draft, {
      ...(resolvedTaskId !== undefined ? { task_id: resolvedTaskId } : {}),
    });
    let mediaBlob: Blob | undefined;
    let traceBlob: Blob | undefined;
    if (draft.kind === "video") {
      const blob = await recordingItemBlob(draft, deps.recording.mediaStore);
      if (!blob || blob.size <= 0) {
        throw new RouterError(
          "recording_media_missing",
          "The recorded video is no longer available locally.",
          { status: 422 },
        );
      }
      mediaBlob = blob;
      if (draft.trace) {
        traceBlob = new Blob([traceDocumentToJson(draft.trace)], { type: "application/json" });
      }
    } else {
      traceBlob = new Blob([traceDocumentToJson(draft.trace)], { type: "application/json" });
    }
    const scope = uploadScope(config.server_url, config.profile?.account_id ?? null);
    let queue = await loadQueueStore(deps.storage);
    let queueItem = queueItemForDraft(queue, draftId);
    if (
      !queueItem ||
      queueItem.server_origin !== scope.server_origin ||
      queueItem.account_id !== scope.account_id
    ) {
      queue = enqueueDraft(removeQueueItem(queue, draftId), draft, {
        projectId,
        serverUrl: config.server_url,
        accountId: config.profile?.account_id ?? null,
        now: now(),
      });
      queueItem = queueItemForDraft(queue, draftId);
      await persistQueueStore(queue, deps.storage);
    }
    if (!queueItem) {
      throw new RouterError("failed", "Could not queue the recording for upload.");
    }
    const api = apiFor(config);
    try {
      await enforceUploadInitCaps(api, projectId, draft, mediaBlob, traceBlob);
      const mediaFilename =
        draft.kind === "video"
          ? draft.media.mime === "video/mp4"
            ? "capture.mp4"
            : "capture.webm"
          : undefined;
      const result = await api.submitCapture({
        projectId,
        submission: metadata,
        ...(mediaBlob ? { mediaBlob, ...(mediaFilename ? { mediaFilename } : {}) } : {}),
        ...(traceBlob ? { traceBlob, traceFilename: "trace.json" } : {}),
        idempotencyKey: queueItem.idempotency_key,
      });
      const latestQueue = await loadQueueStore(deps.storage);
      await persistQueueStore(removeQueueItem(latestQueue, draftId), deps.storage);
      await deleteRecordingItem(draftId, deps.storage);
      try {
        await deps.recording.mediaStore.delete(draftId);
      } catch {
        // best effort
      }
      const safeDraft = redactRecordingItemForUpload(draft);
      const receipt: UploadReceipt = {
        schema_version: 1,
        draft_id: draftId,
        capture_id: result.capture_id,
        round_id: result.round_id,
        project_id: projectId,
        server_origin: scope.server_origin,
        page_title: safeDraft.page_title,
        url: safeDraft.url,
        created_at: now().toISOString(),
        ...(resolvedTaskId ? { task_id: resolvedTaskId } : {}),
      };
      await appendReceipt(receipt, deps.storage);
      return { result, receipt };
    } catch (error) {
      const message = redactSecrets(errorMessage(error), [config.token]).slice(0, 500) || "Upload failed.";
      const retryable = isRetryableApiError(error);
      const retryAfterMs = error instanceof ApiError ? error.retryAfterMs : null;
      const latestQueue = await loadQueueStore(deps.storage);
      if (queueItemForDraft(latestQueue, draftId)) {
        await persistQueueStore(
          recordUploadFailure(latestQueue, draftId, {
            retryable,
            error: message,
            retryAfterMs,
            now: now(),
          }),
          deps.storage,
        );
      }
      try {
        const safe = redactRecordingItemForUpload(draft);
        if (retryable) {
          const { last_error: _drop, ...rest } = safe;
          await saveRecordingItem({ ...rest, upload_state: "local" }, { activate: false }, deps.storage);
        } else {
          await saveRecordingItem(
            { ...safe, upload_state: "failed", last_error: message },
            { activate: false },
            deps.storage,
          );
        }
      } catch {
        // Draft persistence is best effort; original error is returned.
      }
      throw error;
    }
  }

  async function handleApiSubmitCapture(raw: Record<string, unknown>): Promise<MessageResponse> {
    const draftId = requireDraftId(raw);
    const upload = await uploadAnyDraft(draftId, {
      ...(typeof raw.projectId === "string" ? { projectId: raw.projectId } : {}),
      ...("taskId" in raw ? { taskId: raw.taskId as string | null } : {}),
    });
    return okResponse({
      result: upload.result,
      draft_id: draftId,
      receipt: upload.receipt,
    });
  }

  async function handleApiSubmitRecording(raw: Record<string, unknown>): Promise<MessageResponse> {
    const recordingId =
      typeof raw.recordingId === "string" && raw.recordingId.trim() ? raw.recordingId.trim() : requireDraftId(raw);
    if (!isUuidV7(recordingId)) {
      throw new RouterError("validation_failed", "A valid recordingId is required.", { status: 422 });
    }
    const upload = await uploadAnyDraft(recordingId, {
      ...(typeof raw.projectId === "string" ? { projectId: raw.projectId } : {}),
      ...("taskId" in raw ? { taskId: raw.taskId as string | null } : {}),
    });
    return okResponse({
      result: upload.result,
      recording_id: recordingId,
      receipt: upload.receipt,
    });
  }

  async function handleApiProcessQueue(raw: Record<string, unknown>): Promise<MessageResponse> {
    const config = await requireConnectedConfig();
    let queue = await loadQueueStore(deps.storage);
    const retryAll = raw.retryAll === true;
    if (retryAll) {
      for (const item of queue.items) {
        queue = retryQueueItem(queue, item.draft_id, now());
      }
      await persistQueueStore(queue, deps.storage);
    }
    const scope = uploadScope(config.server_url, config.profile?.account_id ?? null);
    // Logical separation: queued items bound to another server/account are never uploaded.
    const due = dueQueueItems(queue, now()).filter(
      (item) => item.server_origin === scope.server_origin && item.account_id === scope.account_id,
    );
    const sent: string[] = [];
    let failed = 0;
    let remaining = 0;
    for (const item of due) {
      try {
        await uploadAnyDraft(item.draft_id, { projectId: item.project_id });
        sent.push(item.draft_id);
      } catch (error) {
        if (error instanceof ApiError || error instanceof RouterError || error instanceof Error) {
          const retryable = isRetryableApiError(error);
          if (!retryable) failed += 1;
          else remaining += 1;
        }
      }
    }
    const after = await loadQueueStore(deps.storage);
    remaining = after.items.length;
    return okResponse({
      processed: due.length,
      sent,
      failed,
      remaining,
      next_retry_at: after.items
        .filter((item) => item.status === "retry_wait" && item.next_retry_at !== null)
        .reduce<number | null>((min, item) => {
          const t = item.next_retry_at as number;
          return min === null || t < min ? t : min;
        }, null),
    });
  }

  async function handleReceiptList(): Promise<MessageResponse> {
    const store = await loadReceiptStore(deps.storage);
    return okResponse({ store });
  }

  // ------------------------------------------------------------------ P5-04 recording/video/trace

  function requireRecordingManager(): RecordingManager {
    if (!deps.recording) {
      throw new RouterError("recording_unavailable", "Recording is unavailable in this context.", {
        status: 422,
      });
    }
    return deps.recording;
  }

  async function activeTabViewport(tabId: number | undefined): Promise<Viewport | undefined> {
    if (typeof tabId !== "number") return undefined;
    try {
      return await deps.readViewport(tabId);
    } catch {
      return undefined;
    }
  }

  function requireRecordingId(raw: Record<string, unknown>): string {
    if (typeof raw.recordingId !== "string" || !isUuidV7(raw.recordingId.trim())) {
      throw new RouterError("validation_failed", "A valid recordingId is required.", { status: 422 });
    }
    return raw.recordingId.trim();
  }

  async function handleRecordingStart(raw: Record<string, unknown>): Promise<MessageResponse> {
    const manager = requireRecordingManager();
    const tab = await deps.getActiveTab();
    const viewport = await activeTabViewport(tab.id);
    const status = await manager.startRecording({
      tab,
      ...(viewport ? { viewport } : {}),
      attachTrace: raw.attachTrace === true,
      userInitiated: raw.userInitiated === true,
    });
    return okResponse({ status });
  }

  async function handleTraceStart(raw: Record<string, unknown>): Promise<MessageResponse> {
    const manager = requireRecordingManager();
    const tab = await deps.getActiveTab();
    const viewport = await activeTabViewport(tab.id);
    const status = await manager.startTrace({
      tab,
      ...(viewport ? { viewport } : {}),
      userInitiated: raw.userInitiated === true,
    });
    return okResponse({ status });
  }

  async function handleRecordingStop(raw: Record<string, unknown>): Promise<MessageResponse> {
    const manager = requireRecordingManager();
    if (raw.kind === "trace") {
      return okResponse({ status: await manager.stopTrace() });
    }
    return okResponse({ status: await manager.stopRecording() });
  }

  async function handleRecordingList(): Promise<MessageResponse> {
    const store = await loadRecordingStore(deps.storage);
    return okResponse({ store });
  }

  async function handleRecordingGet(raw: Record<string, unknown>): Promise<MessageResponse> {
    const recordingId = requireRecordingId(raw);
    const draft = await loadRecordingItem(recordingId, deps.storage);
    if (!draft) throw new RouterError("not_found", "Recording draft not found.", { status: 404 });
    return okResponse({ draft });
  }

  async function handleRecordingSetActive(raw: Record<string, unknown>): Promise<MessageResponse> {
    const recordingId = raw.recordingId === null ? null : requireRecordingId(raw);
    try {
      const store = await setActiveRecordingItem(recordingId, deps.storage);
      return okResponse({ store });
    } catch {
      throw new RouterError("not_found", "Recording draft not found.", { status: 404 });
    }
  }

  async function handleRecordingDelete(raw: Record<string, unknown>): Promise<MessageResponse> {
    const recordingId = requireRecordingId(raw);
    try {
      await deps.recording?.mediaStore.delete(recordingId);
    } catch {
      // best effort
    }
    const store = await deleteRecordingItem(recordingId, deps.storage);
    try {
      const queue = await loadQueueStore(deps.storage);
      if (queueItemForDraft(queue, recordingId)) {
        await persistQueueStore(removeQueueItem(queue, recordingId), deps.storage);
      }
    } catch {
      // queue cleanup is best effort
    }
    return okResponse({ store });
  }

  async function handleRecordingSetAnnotations(raw: Record<string, unknown>): Promise<MessageResponse> {
    const recordingId = requireRecordingId(raw);
    const draft = await loadRecordingItem(recordingId, deps.storage);
    if (!draft) throw new RouterError("not_found", "Recording draft not found.", { status: 404 });
    const updated = replaceRecordingAnnotations(draft, raw.annotations as Annotation[], now());
    await saveRecordingItem(updated, { activate: true }, deps.storage);
    return okResponse({ draft: updated });
  }

  async function handleRecordingUpdateNote(raw: Record<string, unknown>): Promise<MessageResponse> {
    const recordingId = requireRecordingId(raw);
    if (typeof raw.annotationId !== "string" || typeof raw.note !== "string") {
      throw new RouterError("malformed_request", "annotationId and note are required.", {
        status: 400,
      });
    }
    const draft = await loadRecordingItem(recordingId, deps.storage);
    if (!draft) throw new RouterError("not_found", "Recording draft not found.", { status: 404 });
    const updated = updateRecordingAnnotationNote(draft, raw.annotationId, raw.note, now());
    await saveRecordingItem(updated, { activate: true }, deps.storage);
    return okResponse({ draft: updated });
  }

  async function handleRecordingSetSummary(raw: Record<string, unknown>): Promise<MessageResponse> {
    const recordingId = requireRecordingId(raw);
    if (typeof raw.summary !== "string") {
      throw new RouterError("malformed_request", "summary is required.", { status: 400 });
    }
    const draft = await loadRecordingItem(recordingId, deps.storage);
    if (!draft) throw new RouterError("not_found", "Recording draft not found.", { status: 404 });
    const updated = setRecordingSummary(draft, raw.summary, now());
    await saveRecordingItem(updated, { activate: true }, deps.storage);
    return okResponse({ draft: updated });
  }

  async function handleRecordingSetDestination(raw: Record<string, unknown>): Promise<MessageResponse> {
    const recordingId = requireRecordingId(raw);
    const draft = await loadRecordingItem(recordingId, deps.storage);
    if (!draft) throw new RouterError("not_found", "Recording draft not found.", { status: 404 });
    const destination: { project_id?: string | null; task_id?: string | null } = {};
    if ("projectId" in raw) {
      if (raw.projectId !== null && typeof raw.projectId !== "string") {
        throw new RouterError("malformed_request", "projectId must be a string or null.", { status: 400 });
      }
      if (typeof raw.projectId === "string" && raw.projectId.trim()) {
        const projectId = raw.projectId.trim();
        const config = await loadConfig(deps.storage);
        if (!isAllowedProjectId(config, projectId)) {
          throw new RouterError("validation_failed", "Project is not available to this connection.", {
            status: 422,
          });
        }
        destination.project_id = projectId;
      } else {
        destination.project_id = null;
      }
    }
    if ("taskId" in raw) {
      if (raw.taskId !== null && typeof raw.taskId !== "string") {
        throw new RouterError("malformed_request", "taskId must be a string or null.", { status: 400 });
      }
      const taskId = typeof raw.taskId === "string" ? raw.taskId.trim() : "";
      if (taskId && !isUuidV7(taskId)) {
        throw new RouterError("validation_failed", "taskId must be a UUIDv7.", { status: 422 });
      }
      destination.task_id = taskId || null;
    }
    const updated = setRecordingDestination(draft, destination, now());
    await saveRecordingItem(updated, { activate: true }, deps.storage);
    return okResponse({ draft: updated });
  }

  async function handleOffscreenRecordingMessage(raw: Record<string, unknown>): Promise<MessageResponse> {
    const manager = requireRecordingManager();
    const status = await manager.handleOffscreenMessage(raw);
    return okResponse({ status });
  }

  async function route(raw: Record<string, unknown>): Promise<MessageResponse> {
    switch (raw.type) {
      case MSG.captureScreenshot:
        return handleCapture();
      case MSG.overlayReopen:
        return handleReopen(raw);
      case MSG.overlayClose: {
        const draftId = typeof raw.draftId === "string" ? raw.draftId : undefined;
        const closed = await closeOverlayForSession(draftId);
        return okResponse({ closed });
      }
      case MSG.draftGet: {
        const draftId = requireDraftId(raw);
        const draft = await loadDraft(draftId, deps.storage);
        if (!draft) throw new RouterError("not_found", "Draft not found.", { status: 404 });
        return okResponse({ draft });
      }
      case MSG.draftList: {
        const store = await loadDraftStore(deps.storage);
        return okResponse({ store });
      }
      case MSG.draftDelete:
        return handleDraftDelete(raw);
      case MSG.draftSetActive:
        return handleDraftSetActive(raw);
      case MSG.draftSetDestination:
        return handleDraftSetDestination(raw);
      case MSG.draftClearAll:
        return handleDraftClearAll();
      case MSG.draftExportBundle:
        return handleDraftExportBundle();
      case MSG.draftImportBundle:
        return handleDraftImportBundle(raw);
      case MSG.draftSetAnnotations:
        return handleDraftSetAnnotations(raw);
      case MSG.draftUpdateNote:
        return handleDraftUpdateNote(raw);
      case MSG.draftSetSummary:
        return handleDraftSetSummary(raw);
      case MSG.apiTestConnection:
        return handleApiTestConnection(raw);
      case MSG.apiSubmitCapture:
        return handleApiSubmitCapture(raw);
      case MSG.apiSubmitRecording:
        return handleApiSubmitRecording(raw);
      case MSG.apiProcessQueue:
        return handleApiProcessQueue(raw);
      case MSG.apiListTasks:
        return handleApiListTasks(raw);
      case MSG.apiConversation:
        return handleConversation(raw);
      case MSG.apiCreateTaskFromCapture:
        return handleApiCreateTaskFromCapture(raw);
      case MSG.apiAttachCapture:
        return handleApiAttachCapture(raw);
      case MSG.recordingStart:
        return handleRecordingStart(raw);
      case MSG.recordingStop:
        return handleRecordingStop(raw);
      case MSG.recordingCancel: {
        const manager = requireRecordingManager();
        return okResponse({ status: await manager.cancelRecording() });
      }
      case MSG.recordingStatusGet: {
        const manager = requireRecordingManager();
        return okResponse({ status: await manager.getStatus() });
      }
      case MSG.recordingList:
        return handleRecordingList();
      case MSG.recordingGet:
        return handleRecordingGet(raw);
      case MSG.recordingSetActive:
        return handleRecordingSetActive(raw);
      case MSG.recordingDelete:
        return handleRecordingDelete(raw);
      case MSG.recordingSetAnnotations:
        return handleRecordingSetAnnotations(raw);
      case MSG.recordingUpdateNote:
        return handleRecordingUpdateNote(raw);
      case MSG.recordingSetSummary:
        return handleRecordingSetSummary(raw);
      case MSG.recordingSetDestination:
        return handleRecordingSetDestination(raw);
      case MSG.traceStart:
        return handleTraceStart(raw);
      case MSG.traceStop: {
        const manager = requireRecordingManager();
        return okResponse({ status: await manager.stopTrace() });
      }
      case MSG.traceAction: {
        const manager = deps.recording;
        if (manager) {
          manager.handleActionMessage(
            raw,
            typeof raw.tabId === "number" && Number.isInteger(raw.tabId) ? raw.tabId : undefined,
          );
        }
        return okResponse({ accepted: true });
      }
      case MSG.recordingChunk:
      case MSG.recordingWarningEvent:
      case MSG.recordingCompleteEvent:
      case MSG.recordingErrorEvent:
      case MSG.recordingStateEvent:
        return handleOffscreenRecordingMessage(raw);
      case MSG.receiptList:
        return handleReceiptList();
      default:
        return errorResponse("unknown_message", `Unknown message type: ${String(raw.type)}`);
    }
  }

  function toErrorResponse(error: unknown): MessageResponse {
    if (error instanceof CaptureValidationError) {
      return errorResponse("validation_failed", error.message, {
        status: 422,
        details: { issues: error.issues },
      });
    }
    if (error instanceof RouterError) {
      return errorResponse(error.code, redactSecrets(error.message), {
        ...(error.status !== undefined ? { status: error.status } : {}),
        ...(error.details !== undefined
          ? { details: redactJsonValue(error.details) }
          : {}),
      });
    }
    if (error instanceof ApiError) {
      return errorResponse(error.code, redactSecrets(error.message), {
        status: error.status,
        ...(error.details !== undefined
          ? { details: redactJsonValue(error.details) }
          : {}),
      });
    }
    if (error instanceof RecordingError) {
      return errorResponse(error.code, redactSecrets(error.message), {
        ...(error.status !== undefined ? { status: error.status } : {}),
        ...(error.details !== undefined ? { details: redactJsonValue(error.details) } : {}),
      });
    }
    if (error instanceof ConfigError) {
      return errorResponse(error.code, redactSecrets(error.message), { status: 422 });
    }
    if (error instanceof OfflineBundleError) {
      return errorResponse("invalid_bundle", redactSecrets(error.message), { status: 422 });
    }
    if (error instanceof NotFoundError) {
      return errorResponse("not_found", error.message, { status: 404 });
    }
    return errorResponse("failed", redactSecrets(errorMessage(error)));
  }

  return {
    async handleMessage(message: unknown): Promise<MessageResponse> {
      try {
        if (!isRuntimeMessage(message)) {
          return errorResponse("malformed_request", "Malformed message.");
        }
        return await route(message);
      } catch (error) {
        return toErrorResponse(error);
      }
    },
  };
}
