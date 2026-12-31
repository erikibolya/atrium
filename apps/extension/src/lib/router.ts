/**
 * Background service-worker message router. Chrome APIs are injected through RouterDeps so the
 * whole flow (capture -> draft -> overlay -> notes -> redacted upload -> offline queue -> task
 * intake -> offline export/import) is unit-testable under Node with fakes.
 */
import {
  CaptureValidationError,
  isUuidV7,
  newUuidV7,
  type Annotation,
  type CaptureDraft,
  type Viewport,
} from "@atrium/annotations";
import {
  NotFoundError,
  createDraftFromCapture,
  replaceDraftAnnotations,
  setDraftDestination,
  setDraftSummary,
  updateAnnotationNote,
} from "./annotation-bridge.ts";
import {
  ApiError,
  AtriumApi,
  validTaskSearch,
  type TaskSummary,
} from "./api.ts";
import {
  RecordingError,
  RecordingManager,
} from "../background/recording.ts";
import {
  allRecordingItems,
  attachExportMedia,
  emptyRecordingStore,
  loadRecordingItem,
  loadRecordingStore,
  RECORDINGS_STORAGE_KEY,
  removeRecordingItem,
  replaceRecordingAnnotations,
  upsertRecordingItem,
  setActiveRecordingItem,
  setRecordingDestination,
  setRecordingSummary,
  updateRecordingAnnotationNote,
  type RecordingDraftLike,
  type RecordingSession,
  type RecordingStore,
} from "./recording-drafts.ts";
import { createUploads, queueAfterEdit } from "./uploads.ts";
import { matchesDestination } from "./destination.ts";
import { parseTaskFields } from "./task-fields.ts";
import { serializedStorageWrite } from "./storage-writer.ts";
import { cleanVideos, cleanupPatch, videoRetirements } from "./media-cleanup.ts";
import {
  ConfigError,
  MAX_CACHED_PROJECTS,
  disconnectConfig,
  intakeAccess,
  loadConfig,
  normalizeServerUrl,
  requireExpectedConnection,
  sameConnection,
  setConnectionState,
  validatePat,
  validatePatProfile,
  type ConnectionConfig,
  type ConnectionProfile,
  type ProjectOption,
} from "./config.ts";
import {
  emptyDraftStore,
  activeDraft,
  persistDraftStore,
  removeDraft,
  upsertDraft,
  loadDraft,
  loadDraftStore,
  saveDraft,
  setActiveDraft,
  type DraftStore,
} from "./drafts.ts";
import {
  MSG,
  errorResponse,
  isRecord,
  isRuntimeMessage,
  okResponse,
  type MessageResponse,
} from "./messages.ts";
import { readContactSheet, sheetKey } from "./contact-sheet.ts";
import { receiptCommentRequest } from "./receipt-comments.ts";
import {
  OfflineBundleError,
  QUEUE_STORAGE_KEY,
  emptyQueueStore,
  exportOfflineBundle,
  importOfflineBundle,
  loadQueueStore,
  loadReceiptStore,
  persistQueueStore,
  queueItemForDraft,
  removeQueueItem,
  matchesConnection,
  receiptsForConnection,
  updateReceiptTask,
  visibleDrafts,
  type UploadReceipt,
} from "./offline.ts";
import { parsePngDataUrl, type PngInfo } from "./png.ts";
import { redactJsonValue, redactSecrets } from "./redaction.ts";
import type { StorageAreaLike } from "./storage.ts";

export const ACTIVE_SESSION_KEY = "atrium.active.v1";

export interface ActiveCaptureSession {
  schema_version: 1;
  draft_id: string;
  tab_id: number;
  grant: string;
}

export interface RouterTab {
  id?: number;
  windowId?: number;
  url?: string;
  title?: string;
}

export interface RouterDeps {
  uploadsChanged?: () => void;
  storage: StorageAreaLike;
  sessionStorage?: StorageAreaLike;
  now?: () => Date;
  newId?: () => string;
  fetchImpl?: typeof fetch;
  hasOriginPermission?: (serverUrl: string) => Promise<boolean>;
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
  invalidateContactSheets(): void;
  invalidateUploads(config?: ConnectionConfig): void;
  revokeUploadOrigins(origins: string[]): void;
  handleMessage(message: unknown): Promise<MessageResponse>;
  releaseTab(tabId: number): Promise<void>;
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
  token_id: string | null;
  global_role?: ConnectionProfile["global_role"];
  display_name: string | null;
  email: string | null;
  scopes: string[];
  read_only: boolean;
}): ConnectionProfile {
  return {
    account_id: auth.account_id,
    ...(auth.token_id && { token_id: auth.token_id }),
    ...(auth.global_role && { global_role: auth.global_role }),
    display_name: auth.display_name,
    email: auth.email,
    scopes: [...auth.scopes],
    read_only: auth.read_only,
  };
}

function requireAccess(config: ConnectionConfig, action: "readTasks" | "readComments" | "capture" | "create" | "attach" | "discuss") {
  const access = intakeAccess(config);
  if (access[action]) return;
  if (access.archived && action !== "readTasks" && action !== "readComments") {
    throw new RouterError("project_archived", "Archived project.", { status: 409 });
  }
  throw new RouterError("forbidden", "Check project role and token scopes.", { status: 403 });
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
  let sheetContext = new AbortController();
  const now = (): Date => deps.now?.() ?? new Date();
  const newId = (): string => deps.newId?.() ?? newUuidV7(now().getTime());
  const write = <T>(action: () => Promise<T>) => serializedStorageWrite(deps.storage, action);
  const uploads = createUploads({
    storage: deps.storage, session: deps.sessionStorage, media: deps.recording?.mediaStore, now,
    connected: requireConnectedConfig, apiFor, closeOverlay: closeOverlayForSession,
    checkLimits: enforceUploadInitCaps,
    notify: deps.uploadsChanged, hasOriginPermission: deps.hasOriginPermission,
  });

  async function loadActiveSession(): Promise<ActiveCaptureSession | null> {
    if (!deps.sessionStorage) return null;
    const stored = await deps.sessionStorage.get(ACTIVE_SESSION_KEY);
    const raw = stored[ACTIVE_SESSION_KEY];
    if (!isRecord(raw)) return null;
    if (raw.schema_version !== 1) return null;
    if (!isUuidV7(raw.draft_id) || typeof raw.tab_id !== "number" || !isUuidV7(raw.grant)) return null;
    return { schema_version: 1, draft_id: raw.draft_id, tab_id: raw.tab_id, grant: raw.grant };
  }

  async function saveActiveSession(draftId: string, tabId: number, grant: string): Promise<void> {
    if (!deps.sessionStorage) throw new Error("Overlay session storage unavailable.");
    const session: ActiveCaptureSession = {
      schema_version: 1,
      draft_id: draftId,
      tab_id: tabId,
      grant,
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
      await closeOverlayForSession();
      await deps.injectOverlayHost(tabId);
      const grant = newUuidV7();
      await saveActiveSession(draftId, tabId, grant);
      await deps.sendToTab(tabId, { type: MSG.hostOpen, draftId, grant });
      return true;
    } catch {
      await clearActiveSession();
      return false;
    }
  }

  async function closeOverlayForSession(draftId?: string): Promise<boolean> {
    const session = await loadActiveSession();
    if (!session || (draftId !== undefined && session.draft_id !== draftId)) return false;
    await clearActiveSession();
    try {
      await deps.sendToTab(session.tab_id, {
        type: MSG.hostClose,
        draftId: session.draft_id,
        grant: session.grant,
      });
    } catch {
      // tab/overlay may already be gone
    }
    return true;
  }

  function requireDraftId(raw: Record<string, unknown>): string {
    if (typeof raw.draftId !== "string" || raw.draftId === "") {
      throw new RouterError("malformed_request", "draftId is required.", { status: 400 });
    }
    return raw.draftId;
  }

  async function requireConnectedConfig(expected?: unknown): Promise<ConnectionConfig> {
    const config = await loadConfig(deps.storage);
    requireExpectedConnection(config, expected);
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

  // Revalidate the origin and saved destination for every step (including
  // the transition from public health check to Bearer requests). A host can
  // allow ordinary cross-origin fetch even after the Chrome grant is gone.
  async function checkConnection(serverUrl: string, expected?: ConnectionConfig) {
    if (deps.hasOriginPermission && !await deps.hasOriginPermission(serverUrl).catch(() => false)) {
      throw new ApiError({
        status: 403, code: "host_permission_required", message: "Reconnect to confirm server access.",
      });
    }
    if (expected && !sameConnection(expected, await loadConfig(deps.storage))) {
      throw new ApiError({ status: 409, code: "connection_changed", message: "Pairing changed." });
    }
  }

  function fetchFor(serverUrl: string, expected?: ConnectionConfig, sending?: () => void): typeof fetch {
    return async (input, init) => {
      await checkConnection(serverUrl, expected);
      init?.signal?.throwIfAborted();
      if (init?.body instanceof FormData) sending?.();
      return (deps.fetchImpl ?? globalThis.fetch)(input, init);
    };
  }

  function apiFor(config: ConnectionConfig, sending?: () => void): AtriumApi {
    return new AtriumApi({
      serverUrl: config.server_url,
      token: config.token,
      fetchImpl: fetchFor(config.server_url, config, sending),
      newId,
    });
  }

  // ------------------------------------------------------------------ capture + drafts

  async function assertDraftAccess(id: string, expected?: unknown) {
    const queue = await loadQueueStore(deps.storage);
    const config = await loadConfig(deps.storage);
    requireExpectedConnection(config, expected);
    const item = queueItemForDraft(queue, id);
    if (item && config.token && !matchesConnection(item, config)) {
      throw new RouterError("not_found", "Draft not found.", { status: 404 });
    }
  }

  async function displayStores(screens: DraftStore, recordings: RecordingStore) {
    const queue = await loadQueueStore(deps.storage);
    return visibleDrafts(screens, recordings, queue, await loadConfig(deps.storage));
  }

  async function visibleScreens(screens: DraftStore) {
    return (await displayStores(screens, emptyRecordingStore())).store;
  }

  async function visibleRecordings(recordings: RecordingStore) {
    return (await displayStores(emptyDraftStore(), recordings)).recordingStore;
  }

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
    const active = await deps.getActiveTab();
    if (active.id !== tab.id || active.windowId !== tab.windowId || active.url !== tab.url) {
      throw new RouterError("capture_unavailable", "The active tab changed. Capture again.");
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
      await write(() => saveDraft(draft, { activate: true }, deps.storage));
    } catch {
      throw new RouterError(
        "storage_full",
        "Local draft storage is full. Discard an old draft and try again.",
      );
    }
    const overlayOpen = await tryOpenOverlay(tab.id, draft.draft_id);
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
    return okResponse({ draft, overlayOpen: true });
  }

  async function saveEdit(before: CaptureDraft | RecordingDraftLike, after: CaptureDraft | RecordingDraftLike) {
    const queue = await loadQueueStore(deps.storage);
    const next = queueAfterEdit(queue, before, after);
    const patch = next === queue ? {} : { [QUEUE_STORAGE_KEY]: next };
    if (after.kind === "screenshot") {
      const store = await loadDraftStore(deps.storage);
      await persistDraftStore(upsertDraft(store, after), deps.storage, patch);
    } else {
      const store = await loadRecordingStore(deps.storage);
      await deps.storage.set({ ...patch, [RECORDINGS_STORAGE_KEY]: upsertRecordingItem(store, after) });
    }
  }

  async function handleDraftSetAnnotations(raw: Record<string, unknown>): Promise<MessageResponse> {
    const draftId = requireDraftId(raw);
    const draft = await loadDraft(draftId, deps.storage);
    if (!draft) throw new RouterError("not_found", "Draft not found.", { status: 404 });
    const updated = replaceDraftAnnotations(draft, raw.annotations as Annotation[], now());
    if (raw.grant) {
      // Geometry is edited in the overlay. Notes may have changed in the panel
      // since that iframe read its initial draft.
      const known = new Map(draft.annotations.map(annotation => [annotation.id, annotation.note]));
      for (const annotation of updated.annotations) {
        if (!known.has(annotation.id)) continue;
        const note = known.get(annotation.id);
        if (note === undefined) delete annotation.note;
        else annotation.note = note;
      }
    }
    await saveEdit(draft, updated);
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
    await saveEdit(draft, updated);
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
    await saveEdit(draft, updated);
    return okResponse({ draft: updated });
  }

  async function removeDraftEverywhere(draftId: string): Promise<void> {
    await assertDraftAccess(draftId);
    const drafts = await loadDraftStore(deps.storage);
    if (!drafts.drafts.some(item => item.draft_id === draftId)) throw new RouterError("not_found", "Draft not found.");
    const queue = await loadQueueStore(deps.storage);
    await persistDraftStore(removeDraft(drafts, draftId), deps.storage, {
      [QUEUE_STORAGE_KEY]: removeQueueItem(queue, draftId),
    });
  }

  async function handleDraftDelete(raw: Record<string, unknown>): Promise<MessageResponse> {
    const draftId = requireDraftId(raw);
    await write(() => removeDraftEverywhere(draftId));
    await closeOverlayForSession(draftId);
    const store = await loadDraftStore(deps.storage);
    return okResponse({ store: await visibleScreens(store) });
  }

  async function handleDraftSetActive(raw: Record<string, unknown>): Promise<MessageResponse> {
    const draftId = requireDraftId(raw);
    let store;
    try {
      store = await setActiveDraft(draftId, deps.storage);
    } catch {
      throw new RouterError("not_found", "Draft not found.", { status: 404 });
    }
    return okResponse({ store: await visibleScreens(store) });
  }

  async function handleDraftSetDestination(raw: Record<string, unknown>): Promise<MessageResponse> {
    const draftId = requireDraftId(raw);
    const draft = await loadDraft(draftId, deps.storage);
    if (!draft) throw new RouterError("not_found", "Draft not found.", { status: 404 });
    if (raw.expectedDestination !== undefined && !matchesDestination(draft, raw.expectedDestination)) {
      throw new RouterError("upload_changed", "Check the current draft and destination.", { status: 409 });
    }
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
    if (destination.project_id !== undefined && destination.project_id !== draft.project_id && !("taskId" in raw)) {
      destination.task_id = null;
    }
    const updated = setDraftDestination(draft, destination, now());
    await saveEdit(draft, updated);
    return okResponse({ draft: updated });
  }

  async function requireClearAccess(expected: unknown) {
    const config = await loadConfig(deps.storage);
    requireExpectedConnection(config, expected);
    const queue = await loadQueueStore(deps.storage);
    if (config.token && queue.items.some(item => !matchesConnection(item, config))) {
      throw new RouterError("upload_scope", "Disconnect before clearing all local drafts.", { status: 409 });
    }
  }

  async function handleDraftClearAll(expected: unknown): Promise<MessageResponse> {
    const clear = async (active: Pick<RecordingSession, "recording_id" | "kind"> | null) => {
      if (active) throw new RouterError("already_recording", "Finish or cancel the current capture first.", { status: 409 });
      return clearSavedDrafts(expected);
    };
    return deps.recording ? deps.recording.withRecordingReservation(clear) : clear(null);
  }

  async function clearSavedDrafts(expected: unknown): Promise<MessageResponse> {
    await requireClearAccess(expected);
    const session = await loadActiveSession();
    if (session) await closeOverlayForSession(session.draft_id);
    const store = await write(async () => {
      await requireClearAccess(expected);
      const recordingStore = await loadRecordingStore(deps.storage);
      const media = deps.recording?.mediaStore;
      const retired = await videoRetirements(recordingStore.recordings, media);
      const next = await persistDraftStore(emptyDraftStore(), deps.storage, {
        [RECORDINGS_STORAGE_KEY]: emptyRecordingStore(), [QUEUE_STORAGE_KEY]: emptyQueueStore(),
        ...await cleanupPatch(deps.storage, retired),
      }, undefined, true);
      await cleanVideos(deps.storage, media, deps.sessionStorage);
      return next;
    });
    return okResponse({ store });
  }

  async function handleDraftExportBundle(expected: unknown): Promise<MessageResponse> {
    // Take one snapshot after pending edits. A concurrent pairing change must
    // neither select a different account's drafts nor receive this JSON.
    const { config, store: draftStore, recordingStore } = await write(async () => {
      const config = await loadConfig(deps.storage);
      requireExpectedConnection(config, expected);
      const drafts = await loadDraftStore(deps.storage);
      const recorded = await loadRecordingStore(deps.storage);
      const queue = await loadQueueStore(deps.storage);
      return { config, ...visibleDrafts(drafts, recorded, queue, config) };
    });
    if (draftStore.unavailable_count) throw new OfflineBundleError("Some screenshot files are unavailable.");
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
    if (!sameConnection(config, await loadConfig(deps.storage))) {
      throw new ConfigError("connection_changed", "Check the current pairing and project.");
    }
    return okResponse({
      filename: exported.filename,
      json: exported.json,
      count: draftStore.drafts.length + recordings.length,
      omitted: recordings.filter(item => item.kind === "video" && item.media_omitted).length,
    });
  }

  async function handleDraftImportBundle(raw: Record<string, unknown>): Promise<MessageResponse> {
    if (typeof raw.json !== "string" || !raw.json.trim()) {
      throw new RouterError("invalid_bundle", "Offline bundle JSON is required.", { status: 422 });
    }
    try {
      const json = raw.json;
      const commit = (active: Pick<RecordingSession, "recording_id" | "kind"> | null) => write(async () => {
        requireExpectedConnection(await loadConfig(deps.storage), raw.expected);
        const imported = await importOfflineBundle(json, deps.storage, active);
        return okResponse({
          ...(raw.countOnly ? {} : { store: await visibleScreens(imported.store) }),
          imported_count: imported.imported_count,
          imported_recordings_count: imported.imported_recordings_count,
        });
      });
      return await (deps.recording ? deps.recording.withRecordingReservation(commit) : commit(null));
    } catch (error) {
      if (error instanceof OfflineBundleError) {
        throw new RouterError(error.code, error.message, { status: 422 });
      }
      throw error;
    }
  }

  // ------------------------------------------------------------------ connection + API

  async function handleApiTestConnection(raw: Record<string, unknown>): Promise<MessageResponse> {
    const saved = await loadConfig(deps.storage);
    requireExpectedConnection(saved, raw.expected);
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
        if (raw.token === undefined && serverUrl !== saved.server_url) {
          throw new ConfigError("validation_failed", "Provide a new token when changing servers.");
        }
        return validatePat(raw.token !== undefined ? raw.token : saved.token);
      } catch (error) {
        mapConfigError(error);
      }
    })();
    const api = new AtriumApi({
      serverUrl, token, fetchImpl: fetchFor(serverUrl, raw.token === undefined ? saved : undefined), newId,
    });
    const result = await api.testConnection();
    if (useSaved) {
      const current = await loadConfig(deps.storage);
      if (!sameConnection(current, saved)) {
        throw new RouterError("connection_changed", "Pairing changed during verification.", { status: 409 });
      }
    }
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
          await disconnectConfig(deps.storage, saved);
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
    if (!isUuidV7(profile.account_id) || result.auth.kind !== "pat") {
      throw new RouterError("not_pat", "A verified Atrium PAT account is required.", { status: 403 });
    }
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
        saved,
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

  // Resolve only the two currently visible drafts. Never accept arbitrary
  // task IDs in a search message, or query another installation's hidden queue.
  async function currentDestinations(config: ConnectionConfig) {
    return write(async () => {
      const { store, recordingStore } = visibleDrafts(
        await loadDraftStore(deps.storage), await loadRecordingStore(deps.storage),
        await loadQueueStore(deps.storage), config,
      );
      const recording = allRecordingItems(recordingStore).find(item => item.draft_id === recordingStore.active_id);
      const ids = new Set<string>();
      for (const draft of [activeDraft(store), recording]) {
        if (draft && draft.project_id === config.project_id && isUuidV7(draft.task_id)) ids.add(draft.task_id);
      }
      return ids;
    });
  }

  async function handleApiListTasks(raw: Record<string, unknown>): Promise<MessageResponse> {
    const config = await requireConnectedConfig(raw.expected);
    const projectId = config.project_id;
    if (!projectId) {
      throw new RouterError("project_required", "No project is selected for this connection.", {
        status: 422,
      });
    }
    if (!isUuidV7(config.profile?.account_id) || !isUuidV7(projectId) ||
        !config.projects.some(project => project.id === projectId) ||
        (raw.projectId !== undefined && raw.projectId !== projectId) ||
        (raw.search !== undefined && !validTaskSearch(raw.search, config.token)) ||
        (raw.includeDestinations !== undefined && typeof raw.includeDestinations !== "boolean")) {
      throw new RouterError("validation_failed", "Check the selected project and task search.", {
        status: 422,
      });
    }
    requireAccess(config, "readTasks");
    const api = apiFor(config);
    try {
      const tasks: TaskSummary[] = await api.listTasks(projectId, 50, raw.search);
      const matches = tasks.length;
      if (raw.includeDestinations) {
        await checkConnection(config.server_url, config);
        const ids = await currentDestinations(config);
        for (const id of ids) {
          if (tasks.some(task => task.id === id)) continue;
          try {
            tasks.push(await api.taskById(projectId, id));
          } catch (error) {
            // A missing, inaccessible or inconsistent detail cannot validate a
            // destination. Other verified tasks are still usable.
            if (!(error instanceof ApiError) || error.code === "host_permission_required" ||
                (![403, 404].includes(error.status) && error.code !== "invalid_response")) throw error;
          }
        }
      }
      await checkConnection(config.server_url, config);
      return okResponse({ tasks, matches });
    } catch (error) {
      if (error instanceof ApiError) {
        if (error.code !== "host_permission_required" && [403, 404, 405, 501].includes(error.status)) {
          throw new RouterError("tasks_unavailable", "Tasks are unavailable for this project.", {
            status: error.status,
            details: { upstream_code: error.code },
          });
        }
      }
      throw error;
    }
  }

  async function requireReceipt(raw: Record<string, unknown>, config: ConnectionConfig, strict = false) {
    const store = receiptsForConnection(await loadReceiptStore(deps.storage), config);
    const [receipt, ...older] = store.receipts;
    if (!receipt || !isUuidV7(receipt.capture_id) || receipt.capture_id !== raw.captureId ||
        older.some(item => item.capture_id.toLowerCase() === receipt.capture_id.toLowerCase()) ||
        ((strict || "projectId" in raw) && raw.projectId !== receipt.project_id) ||
        ((strict || "accountId" in raw) && raw.accountId !== receipt.account_id)) {
      throw new RouterError("not_found", "Receipt unavailable.", { status: 404 });
    }
    return receipt;
  }

  async function checkReceipt(raw: Record<string, unknown>, config: ConnectionConfig, original: UploadReceipt) {
    const current = await requireReceipt(raw, config);
    if (current.draft_id !== original.draft_id || current.created_at !== original.created_at ||
        current.kind !== original.kind || current.round_id !== original.round_id ||
        current.task_id !== original.task_id || current.task_round_id !== original.task_round_id) {
      throw new RouterError("not_found", "Receipt changed.", { status: 404 });
    }
    await checkConnection(config.server_url, config);
  }

  async function handleReceiptComments(raw: Record<string, unknown>): Promise<MessageResponse> {
    const config = await requireConnectedConfig(raw.expected);
    const receipt = await requireReceipt(raw, config, true);
    requireAccess(config, "readComments");
    if (raw.body !== undefined) requireAccess(config, "capture");
    const result = await receiptCommentRequest(apiFor(config), config, receipt, raw);
    await checkReceipt(raw, config, receipt);
    return okResponse(result);
  }

  async function handleConversation(raw: Record<string, unknown>): Promise<MessageResponse> {
    const config = await requireConnectedConfig(raw.expected);
    const receipt = await requireReceipt(raw, config, true);
    if (receipt.task_id || receipt.kind !== "screenshot") {
      throw new RouterError("not_found", "Screenshot discussion unavailable.", { status: 404 });
    }
    requireAccess(config, "discuss");
    const request = raw.request;
    let body;
    if (request !== undefined) {
      if (!isRecord(request) || typeof request.question !== "string" || typeof request.request_id !== "string" || typeof request.draft !== "boolean" ||
          request.question !== redactSecrets(request.question, [config.token])) throw new RouterError("validation_failed", "Check question.", { status: 422 });
      body = { request_id: request.request_id, question: request.question, draft: request.draft };
    }
    const view = await apiFor(config).conversation(receipt.project_id, receipt.capture_id, body);
    await checkReceipt(raw, config, receipt);
    return okResponse({ view });
  }

  async function handleApiCreateTaskFromCapture(raw: Record<string, unknown>): Promise<MessageResponse> {
    const config = await requireConnectedConfig(raw.expected);
    if (typeof raw.captureId !== "string" || !isUuidV7(raw.captureId.trim())) {
      throw new RouterError("validation_failed", "A valid captureId is required.", { status: 422 });
    }
    if (typeof raw.title !== "string" || !raw.title.trim()) {
      throw new RouterError("validation_failed", "A task title is required.", { status: 422 });
    }
    const receipt = await requireUnlinked(raw, config);
    requireAccess(config, raw.approvedDraft === undefined ? "create" : "discuss");
    const fields = parseTaskFields(raw, config.token);
    if ("error" in fields || "queue" in raw || "kind" in raw) {
      throw new RouterError("validation_failed", "Check the task fields.", { status: 422 });
    }
    const { title, description, acceptanceCriteria, priority, roleKey } = fields.data;
    const api = apiFor(config);
    const value = raw.approvedDraft;
    let approved;
    if (value !== undefined) {
      if (receipt.kind !== "screenshot" || !isRecord(value) || typeof value.turn_id !== "string" || !isUuidV7(value.turn_id) ||
          typeof value.documentation !== "string" || typeof value.acceptance_criteria !== "string" ||
          [value.documentation, value.acceptance_criteria].some(text => !text.trim() || text !== redactSecrets(text, [config.token]))) {
        throw new RouterError("validation_failed", "Check documentation.", { status: 422 });
      }
      approved = { turn_id: value.turn_id, documentation: value.documentation, acceptance_criteria: value.acceptance_criteria };
    }
    const result = await api.createTaskFromCapture(receipt, {
      ...(approved ? { approved_draft: approved } : {}),
      title,
      ...(description ? { description } : {}),
      ...(acceptanceCriteria && { acceptance_criteria: acceptanceCriteria }),
      ...(priority !== undefined && { priority }),
      ...(roleKey && { role_key: roleKey }),
    });
    await saveTaskLink(raw, config, receipt, result);
    return okResponse({ result });
  }

  async function requireUnlinked(raw: Record<string, unknown>, config: ConnectionConfig) {
    const receipt = await requireReceipt(raw, config, raw.approvedDraft !== undefined);
    if (receipt.task_id || receipt.task_round_id) {
      throw new RouterError("idempotency_conflict", "This capture already has a task.", { status: 409 });
    }
    return receipt;
  }

  async function saveTaskLink(
    raw: Record<string, unknown>, config: ConnectionConfig, receipt: UploadReceipt,
    result: { task_id: string; task_title: string; round_id: string },
  ) {
    await write(async () => {
      await checkReceipt(raw, config, receipt);
      try {
        await updateReceiptTask(receipt.capture_id, {
          task_id: result.task_id, task_title: result.task_title, task_round_id: result.round_id,
        }, deps.storage, config);
      } catch {
        throw new RouterError("receipt_save_failed", "The server confirmed the link but local storage failed.");
      }
    });
  }

  async function handleApiAttachCapture(raw: Record<string, unknown>): Promise<MessageResponse> {
    const config = await requireConnectedConfig(raw.expected);
    if (typeof raw.captureId !== "string" || !isUuidV7(raw.captureId.trim())) {
      throw new RouterError("validation_failed", "A valid captureId is required.", { status: 422 });
    }
    if (typeof raw.taskId !== "string" || !isUuidV7(raw.taskId.trim())) {
      throw new RouterError("validation_failed", "A valid taskId is required.", { status: 422 });
    }
    const receipt = await requireUnlinked(raw, config);
    requireAccess(config, "attach");
    const summary =
      typeof raw.summary === "string" && raw.summary.trim()
        ? redactSecrets(raw.summary.trim(), [config.token]).slice(0, 4000)
        : undefined;
    const api = apiFor(config);
    const result = await api.attachCaptureToTask(receipt, {
      task_id: raw.taskId.trim(),
      ...(summary ? { summary } : {}),
    });
    const title =
      typeof raw.taskTitle === "string" && raw.taskTitle.trim()
        ? raw.taskTitle.trim()
        : raw.taskId.trim();
    await saveTaskLink(raw, config, receipt, { ...result, task_title: redactSecrets(title, [config.token]) });
    return okResponse({ result });
  }

  async function enforceUploadInitCaps(
    api: AtriumApi,
    projectId: string,
    draft: RecordingDraftLike,
    mediaBlob: Blob | undefined,
    traceBlob: Blob | undefined,
    signal: AbortSignal,
  ): Promise<void> {
    const declaredSize = draft.kind === "video" ? (mediaBlob?.size ?? draft.media.size_bytes) : (traceBlob?.size ?? 0);
    let limits: Record<string, unknown>;
    try {
      limits = await api.initUpload(projectId, {
        kind: draft.kind,
        source: "extension",
        ...(declaredSize > 0 ? { declared_size_bytes: declaredSize } : {}),
      }, signal);
    } catch (error) {
      if (error instanceof ApiError && [404, 405, 501].includes(error.status)) return;
      throw error;
    }
    const numberField = (key: string): number | null => {
      const value = limits[key];
      return typeof value === "number" && Number.isFinite(value) && value >= 0 ? value : null;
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
      if (maxFps !== null && (maxFps === 0 || (draft.media.fps !== undefined && draft.media.fps > maxFps))) {
        throw new ApiError({
          status: 422,
          code: "validation_failed",
          message: "Recording exceeds the server frame-rate cap.",
        });
      }
      const maxFrames = numberField("max_frame_count");
      if (maxFrames !== null && (maxFrames === 0 || (draft.media.frame_count !== undefined && draft.media.frame_count > maxFrames))) {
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

  async function handleApiSubmitCapture(raw: Record<string, unknown>): Promise<MessageResponse> {
    const draftId = requireDraftId(raw);
    const upload = await uploads.submit(draftId, {
      expected: raw.expected,
      expectedDestination: raw.expectedDestination,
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
    const upload = await uploads.submit(recordingId, {
      expected: raw.expected,
      expectedDestination: raw.expectedDestination,
      ...(typeof raw.projectId === "string" ? { projectId: raw.projectId } : {}),
      ...("taskId" in raw ? { taskId: raw.taskId as string | null } : {}),
    });
    return okResponse({
      result: upload.result,
      recording_id: recordingId,
      receipt: upload.receipt,
    });
  }

  async function cancelUpload(raw: Record<string, unknown>): Promise<MessageResponse> {
    const draftId = requireDraftId(raw);
    if ("attemptId" in raw) {
      await uploads.cancel(draftId, raw.attemptId, raw.expected);
      return okResponse({ draft_id: draftId });
    }
    if (uploads.busy(draftId)) throw new RouterError("upload_busy", "This draft is already being sent.");
    const queue = await loadQueueStore(deps.storage);
    const item = queueItemForDraft(queue, draftId);
    const config = await loadConfig(deps.storage);
    requireExpectedConnection(config, raw.expected);
    if (!item || raw.key !== item.idempotency_key || !matchesConnection(item, config) ||
        (item.hold === "cancelled" && raw.removeAttempt !== item.attempt_id)) {
      throw new RouterError("not_found", "Queue entry changed.");
    }
    await persistQueueStore(removeQueueItem(queue, draftId), deps.storage);
    return okResponse({ draft_id: draftId });
  }

  async function handleContactSheet(raw: Record<string, unknown>): Promise<MessageResponse> {
    const unavailable = okResponse({ sheet: { state: "unavailable" } });
    const { signal } = sheetContext;
    const { receiptKey, expected } = raw;
    if (!deps.hasOriginPermission || !expected || typeof receiptKey !== "string" ||
        Object.keys(raw).some(key => !["type", "expected", "receiptKey"].includes(key))) return unavailable;
    try {
      const config = await requireConnectedConfig(expected);
      // The key only selects a stored receipt. Never parse IDs out of the message.
      // Even a row without usable media can make a capture identity ambiguous.
      async function current() {
        const [latest, store] = await Promise.all([loadConfig(deps.storage), loadReceiptStore(deps.storage)]);
        signal.throwIfAborted();
        if (!sameConnection(latest, config)) throw Error("Connection changed");
        const scoped = receiptsForConnection(store, latest).receipts;
        const matches = scoped.filter(item => sheetKey(latest, item) === receiptKey);
        const receipt = matches[0];
        if (!receipt || matches.length !== 1 || scoped.some(item => item !== receipt &&
            item.capture_id.toLowerCase() === receipt.capture_id.toLowerCase())) {
          throw Error("Receipt changed");
        }
        return receipt;
      }
      const receipt = await current();
      const fetchChecked = fetchFor(config.server_url, config);
      const sheet = await readContactSheet(async (input, init) => {
        await current();
        return fetchChecked(input, init);
      }, config, expected, receipt, signal);
      if (sheet.state !== "available" || !await deps.hasOriginPermission(config.server_url)) return unavailable;
      await current();
      return okResponse({ sheet });
    } catch {
      return unavailable;
    }
  }

  async function handleReceiptList(): Promise<MessageResponse> {
    const store = receiptsForConnection(await loadReceiptStore(deps.storage), await loadConfig(deps.storage));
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
    const target = raw.target;
    const changed = () => new RecordingError("consent_required", "Confirm the current tab again.", { status: 422 });
    if (raw.userInitiated !== true || !isRecord(target)) throw changed();
    // The panel's target is only an assertion. Always select the current tab
    // through Chrome, then check it again after asynchronous preparation.
    const tab = await deps.getActiveTab();
    if (!tab.url || !isCapturableUrl(tab.url) || tab.id !== target.id || tab.windowId !== target.windowId ||
        new URL(tab.url).origin !== target.origin) throw changed();
    const viewport = await activeTabViewport(tab.id);
    const input = {
      tab,
      ...(viewport ? { viewport } : {}),
      userInitiated: true,
      async verifyTarget() {
        const active = await deps.getActiveTab();
        if (tab.id !== active.id || tab.windowId !== active.windowId || tab.url !== active.url) throw changed();
      },
    };
    const status = raw.type === MSG.traceStart
      ? await manager.startTrace(input)
      : await manager.startRecording({ ...input, attachTrace: raw.attachTrace === true });
    return okResponse({ status });
  }

  async function handleRecordingStop(raw: Record<string, unknown>): Promise<MessageResponse> {
    const manager = requireRecordingManager();
    const recordingId = requireRecordingId(raw);
    if (raw.type === MSG.traceStop || raw.kind === "trace") {
      return okResponse({ status: await manager.stopTrace(recordingId) });
    }
    return okResponse({ status: await manager.stopRecording(recordingId) });
  }

  async function handleRecordingList(): Promise<MessageResponse> {
    const store = await loadRecordingStore(deps.storage);
    return okResponse({ store: await visibleRecordings(store) });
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
      return okResponse({ store: await visibleRecordings(store) });
    } catch {
      throw new RouterError("not_found", "Recording draft not found.", { status: 404 });
    }
  }

  async function handleRecordingDelete(raw: Record<string, unknown>): Promise<MessageResponse> {
    const recordingId = requireRecordingId(raw);
    const recordingStore = await loadRecordingStore(deps.storage);
    const item = allRecordingItems(recordingStore).find(item => item.draft_id === recordingId);
    if (!item) throw new RouterError("not_found", "Recording not found.", { status: 404 });
    const store = removeRecordingItem(recordingStore, recordingId);
    const queue = await loadQueueStore(deps.storage);
    const media = deps.recording?.mediaStore;
    const retired = await videoRetirements([item], media);
    await deps.storage.set({
      [RECORDINGS_STORAGE_KEY]: store,
      [QUEUE_STORAGE_KEY]: removeQueueItem(queue, recordingId),
      ...await cleanupPatch(deps.storage, retired),
    });
    if (retired.length) await cleanVideos(deps.storage, media, deps.sessionStorage, recordingId);
    return okResponse({ store: await visibleRecordings(store) });
  }

  async function handleRecordingSetAnnotations(raw: Record<string, unknown>): Promise<MessageResponse> {
    const recordingId = requireRecordingId(raw);
    const draft = await loadRecordingItem(recordingId, deps.storage);
    if (!draft) throw new RouterError("not_found", "Recording draft not found.", { status: 404 });
    const updated = replaceRecordingAnnotations(draft, raw.annotations as Annotation[], now());
    await saveEdit(draft, updated);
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
    await saveEdit(draft, updated);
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
    await saveEdit(draft, updated);
    return okResponse({ draft: updated });
  }

  async function handleRecordingSetDestination(raw: Record<string, unknown>): Promise<MessageResponse> {
    const recordingId = requireRecordingId(raw);
    const draft = await loadRecordingItem(recordingId, deps.storage);
    if (!draft) throw new RouterError("not_found", "Recording draft not found.", { status: 404 });
    if (raw.expectedDestination !== undefined && !matchesDestination(draft, raw.expectedDestination)) {
      throw new RouterError("upload_changed", "Check the current draft and destination.", { status: 409 });
    }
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
    if (destination.project_id !== undefined && destination.project_id !== draft.project_id && !("taskId" in raw)) {
      destination.task_id = null;
    }
    const updated = setRecordingDestination(draft, destination, now());
    await saveEdit(draft, updated);
    return okResponse({ draft: updated });
  }

  async function handleOffscreenRecordingMessage(raw: Record<string, unknown>): Promise<MessageResponse> {
    const manager = requireRecordingManager();
    const status = await manager.handleOffscreenMessage(raw);
    return okResponse({ status });
  }

  async function route(raw: Record<string, unknown>): Promise<MessageResponse> {
    // The panel may have been open while a different window changed accounts.
    // Check access within the serialized turn for draft mutations.
    if (typeof raw.draftId === "string" && raw.type !== MSG.overlayClose && raw.type !== MSG.cancelUpload &&
        raw.type !== MSG.apiSubmitCapture) {
      await assertDraftAccess(raw.draftId, raw.expected);
    } else if (typeof raw.recordingId === "string" && (raw.type === MSG.recordingGet || mutations.has(String(raw.type)))) {
      await assertDraftAccess(raw.recordingId.trim(), raw.expected);
    }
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
        return okResponse({ store: await visibleScreens(store) });
      }
      case MSG.draftDelete:
        return handleDraftDelete(raw);
      case MSG.draftSetActive:
        return handleDraftSetActive(raw);
      case MSG.draftSetDestination:
        return handleDraftSetDestination(raw);
      case MSG.draftClearAll:
        return handleDraftClearAll(raw.expected);
      case MSG.draftExportBundle:
        return handleDraftExportBundle(raw.expected);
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
        if (raw.inspect === true) return okResponse({ uploads: await uploads.inspect(raw.expected) });
        if ("retryId" in raw) {
          if (!isUuidV7(raw.retryId)) throw new RouterError("validation_failed", "Invalid draft.");
          return okResponse(await uploads.retryOne(raw.retryId, raw.key, raw.attemptId, raw.expected));
        }
        return okResponse(await uploads.process(raw.retryAll === true, raw.expected));
      case MSG.cancelUpload:
        return cancelUpload(raw);
      case MSG.apiListTasks:
        return handleApiListTasks(raw);
      case MSG.apiReceiptComments:
        return handleReceiptComments(raw);
      case MSG.apiConversation:
        return handleConversation(raw);
      case MSG.apiCreateTaskFromCapture:
        return handleApiCreateTaskFromCapture(raw);
      case MSG.apiAttachCapture:
        return handleApiAttachCapture(raw);
      case MSG.recordingStart:
      case MSG.traceStart:
        return handleRecordingStart(raw);
      case MSG.recordingStop:
      case MSG.traceStop:
        return handleRecordingStop(raw);
      case MSG.recordingReleaseUnused:
        await requireRecordingManager().releaseUnusedPermission();
        return okResponse({});
      case MSG.recordingCancel: {
        const manager = requireRecordingManager();
        return okResponse({ status: await manager.cancelRecording(requireRecordingId(raw)) });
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
      case MSG.contactSheet:
        return handleContactSheet(raw);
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
      return errorResponse(error.code, redactSecrets(error.message), { status: 422 });
    }
    if (error instanceof NotFoundError) {
      return errorResponse("not_found", error.message, { status: 404 });
    }
    return errorResponse("failed", redactSecrets(errorMessage(error)));
  }

  const mutations = new Set<string>([
    MSG.draftSetActive, MSG.draftSetDestination, MSG.draftSetAnnotations,
    MSG.draftUpdateNote, MSG.draftSetSummary, MSG.cancelUpload, MSG.recordingSetActive,
    MSG.recordingDelete, MSG.recordingSetAnnotations, MSG.recordingUpdateNote,
    MSG.recordingSetSummary, MSG.recordingSetDestination,
  ]);
  return {
    invalidateContactSheets() {
      sheetContext.abort();
      sheetContext = new AbortController();
    },
    invalidateUploads: uploads.invalidate,
    revokeUploadOrigins: uploads.revoke,
    async releaseTab(tabId) {
      const session = await loadActiveSession();
      if (session?.tab_id === tabId) await closeOverlayForSession(session.draft_id);
    },
    async handleMessage(message: unknown): Promise<MessageResponse> {
      try {
        if (!isRuntimeMessage(message)) {
          return errorResponse("malformed_request", "Malformed message.");
        }
        if (mutations.has(message.type)) return await write(() => route(message));
        return await route(message);
      } catch (error) {
        return toErrorResponse(error);
      }
    },
  };
}
