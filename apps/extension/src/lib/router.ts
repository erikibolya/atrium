/**
 * Background service-worker message router. Chrome APIs are injected through RouterDeps so the
 * whole flow (capture -> draft -> overlay -> notes -> provisional upload) is unit-testable under
 * Node with fakes.
 */
import {
  CaptureValidationError,
  assertValidDraft,
  newUuidV7,
  type Annotation,
  type Viewport,
} from "@atrium/annotations";
import {
  NotFoundError,
  createDraftFromCapture,
  draftToSubmissionPayload,
  replaceDraftAnnotations,
  setDraftSummary,
  updateAnnotationNote,
} from "./annotation-bridge.ts";
import { ApiError, AtriumApi } from "./api.ts";
import { loadConfig, normalizeServerUrl, validatePat } from "./config.ts";
import { deleteDraft, loadDraft, loadDraftStore, saveDraft } from "./drafts.ts";
import {
  MSG,
  errorResponse,
  isRecord,
  isRuntimeMessage,
  okResponse,
  type MessageResponse,
} from "./messages.ts";
import { parsePngDataUrl, pngDataUrlToBlob, type PngInfo } from "./png.ts";
import { redactSecrets } from "./redaction.ts";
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
  getActiveTab(tabId?: number): Promise<RouterTab>;
  captureVisibleTab(windowId: number): Promise<string>;
  readViewport(tabId: number): Promise<Viewport>;
  injectOverlayHost(tabId: number): Promise<void>;
  sendToTab(tabId: number, message: unknown): Promise<void>;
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

/** Only regular http(s) pages can be captured/annotated. */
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

export function createRouter(deps: RouterDeps): Router {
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
    const now = deps.now?.() ?? new Date();
    const draftId = deps.newId?.() ?? newUuidV7(now.getTime());
    const draft = createDraftFromCapture({
      draftId,
      now,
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
    const updated = replaceDraftAnnotations(draft, raw.annotations as Annotation[], deps.now?.());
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
    const updated = updateAnnotationNote(
      draft,
      raw.annotationId,
      raw.note,
      deps.now?.(),
    );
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
    const updated = setDraftSummary(draft, raw.summary, deps.now?.());
    await saveDraft(updated, { activate: true }, deps.storage);
    return okResponse({ draft: updated });
  }

  async function handleDraftDelete(raw: Record<string, unknown>): Promise<MessageResponse> {
    const draftId = requireDraftId(raw);
    const store = await deleteDraft(draftId, deps.storage);
    await closeOverlayForSession(draftId);
    return okResponse({ store });
  }

  async function handleApiTestConnection(raw: Record<string, unknown>): Promise<MessageResponse> {
    if (typeof raw.server_url !== "string" || typeof raw.token !== "string") {
      throw new RouterError("malformed_request", "server_url and token are required.", {
        status: 400,
      });
    }
    let serverUrl: string;
    let token: string;
    try {
      serverUrl = normalizeServerUrl(raw.server_url);
      token = validatePat(raw.token);
    } catch (error) {
      throw new RouterError("validation_failed", errorMessage(error), { status: 422 });
    }
    const api = new AtriumApi({ serverUrl, token, fetchImpl: deps.fetchImpl });
    const result = await api.testConnection();
    return okResponse({ result });
  }

  async function handleApiSubmitCapture(raw: Record<string, unknown>): Promise<MessageResponse> {
    const draftId = requireDraftId(raw);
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
    const draft = await loadDraft(draftId, deps.storage);
    if (!draft) throw new RouterError("not_found", "Draft not found.", { status: 404 });
    const submission = draftToSubmissionPayload(draft);
    const imageBlob = pngDataUrlToBlob(draft.image_data_url);
    const api = new AtriumApi({
      serverUrl: config.server_url,
      token: config.token,
      fetchImpl: deps.fetchImpl,
    });
    try {
      const result = await api.submitCapture({ projectId, submission, imageBlob });
      await deleteDraft(draftId, deps.storage);
      await closeOverlayForSession(draftId);
      return okResponse({ result, draft_id: draftId });
    } catch (error) {
      const message = redactSecrets(errorMessage(error), [config.token]).slice(0, 500);
      try {
        const updated = assertValidDraft({
          ...draft,
          upload_state: "failed",
          last_error: message || "Upload failed.",
        });
        await saveDraft(updated, { activate: false }, deps.storage);
      } catch {
        // Draft persistence is best effort; the original error is still returned.
      }
      throw error;
    }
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
      return errorResponse(error.code, error.message, {
        ...(error.status !== undefined ? { status: error.status } : {}),
        ...(error.details !== undefined ? { details: error.details } : {}),
      });
    }
    if (error instanceof ApiError) {
      return errorResponse(error.code, error.message, {
        status: error.status,
        ...(error.details !== undefined ? { details: error.details } : {}),
      });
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


