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
  /** Explicit panel request for a verified preview of the current upload. */
  contactSheet: "atrium.receipt.contactSheet",
  /** API operations executed in the background service worker (Bearer never in pages) */
  apiTestConnection: "atrium.api.testConnection",
  apiSubmitCapture: "atrium.api.submitCapture",
  apiProcessQueue: "atrium.api.processQueue",
  cancelUpload: "atrium.api.cancelUpload",
  uploadsChanged: "atrium.uploads.changed",
  apiListTasks: "atrium.api.listTasks",
  apiReceiptComments: "atrium.api.receiptComments",
  apiConversation: "atrium.api.conversation",
  apiCreateTaskFromCapture: "atrium.api.createTaskFromCapture",
  apiAttachCapture: "atrium.api.attachCapture",
  /** P5-04 recording/video/trace control messages (explicit user click only) */
  recordingStart: "atrium.recording.start",
  recordingStop: "atrium.recording.stop",
  recordingCancel: "atrium.recording.cancel",
  /** Worker -> open panels: restore disconnect notifications after MV3 restart. */
  recordingReconnect: "atrium.recording.reconnect",
  recordingReleaseUnused: "atrium.recording.releaseUnused",
  recordingStatusGet: "atrium.recording.status",
  recordingList: "atrium.recording.list",
  recordingGet: "atrium.recording.get",
  recordingSetActive: "atrium.recording.setActive",
  recordingDelete: "atrium.recording.delete",
  recordingSetAnnotations: "atrium.recording.setAnnotations",
  recordingUpdateNote: "atrium.recording.updateNote",
  recordingSetSummary: "atrium.recording.setSummary",
  recordingSetDestination: "atrium.recording.setDestination",
  apiSubmitRecording: "atrium.api.submitRecording",
  traceStart: "atrium.trace.start",
  traceStop: "atrium.trace.stop",
  /** content/action-trace.ts -> background: sanitized action metadata (never keystrokes) */
  traceAction: "atrium.trace.action",
  /** background -> content/action-trace.ts: remove listeners for this tab */
  traceStopInTab: "atrium.trace.stopInTab",
  /** background <-> offscreen recording document */
  offscreenRecordingStart: "atrium.offscreen.recording.start",
  offscreenRecordingStop: "atrium.offscreen.recording.stop",
  offscreenRecordingCancel: "atrium.offscreen.recording.cancel",
  recordingChunk: "atrium.recording.chunk",
  recordingWarningEvent: "atrium.recording.warning",
  recordingCompleteEvent: "atrium.recording.complete",
  recordingErrorEvent: "atrium.recording.error",
  recordingStateEvent: "atrium.recording.stateEvent",
} as const;

export interface UploadProgress {
  draftId: string;
  attemptId: string;
  phase: "preparing" | "sending" | "confirming";
}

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
