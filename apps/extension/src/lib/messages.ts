/** Typed message protocol between side panel, overlay iframe, content host and background. */

export const MSG = {
  /** sidepanel -> background: capture screenshot, create draft, inject + open overlay */
  captureScreenshot: "atrium.capture.screenshot",
  /** sidepanel -> background: inject + open overlay for an existing draft */
  overlayReopen: "atrium.overlay.reopen",
  /** overlay iframe -> background: ask content host to remove the overlay */
  overlayClose: "atrium.overlay.close",
  /** background -> content host (tabs.sendMessage) */
  hostOpen: "atrium.overlay.host.open",
  hostClose: "atrium.overlay.host.close",
  hostStatus: "atrium.overlay.host.status",
  /** draft operations routed through background (single writer) */
  draftGet: "atrium.draft.get",
  draftList: "atrium.draft.list",
  draftDelete: "atrium.draft.delete",
  draftSetAnnotations: "atrium.draft.setAnnotations",
  draftUpdateNote: "atrium.draft.updateNote",
  draftSetSummary: "atrium.draft.setSummary",
  draftSetActive: "atrium.draft.setActive",
  draftSetDestination: "atrium.draft.setDestination",
  draftClearAll: "atrium.draft.clearAll",
  draftExportBundle: "atrium.draft.exportBundle",
  draftImportBundle: "atrium.draft.importBundle",
  receiptList: "atrium.receipt.list",
  /** API operations executed in the background service worker (Bearer never in pages) */
  apiTestConnection: "atrium.api.testConnection",
  apiSubmitCapture: "atrium.api.submitCapture",
  apiProcessQueue: "atrium.api.processQueue",
  apiListTasks: "atrium.api.listTasks",
  apiCreateTaskFromCapture: "atrium.api.createTaskFromCapture",
  apiAttachCapture: "atrium.api.attachCapture",
} as const;

export interface RuntimeMessage {
  type: string;
  [key: string]: unknown;
}

export interface MessageError {
  code: string;
  message: string;
  status?: number;
  details?: unknown;
}

export type MessageResponse<T extends object = Record<string, unknown>> =
  | ({ ok: true } & T)
  | { ok: false; error: MessageError };

export function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function isRuntimeMessage(value: unknown): value is RuntimeMessage {
  return isRecord(value) && typeof value.type === "string";
}

export function okResponse<T extends object>(payload: T): { ok: true } & T {
  return { ok: true, ...payload };
}

export function errorResponse(
  code: string,
  message: string,
  options: { status?: number; details?: unknown } = {},
): { ok: false; error: MessageError } {
  const error: MessageError = { code, message };
  if (options.status !== undefined) error.status = options.status;
  if (options.details !== undefined) error.details = options.details;
  return { ok: false, error };
}
