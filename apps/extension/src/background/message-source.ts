import { isUuidV7 } from "@atrium/annotations";
import { isRecord, isRuntimeMessage, MSG } from "../lib/messages.ts";
import { ACTIVE_SESSION_KEY } from "../lib/router.ts";
import type { StorageAreaLike } from "../lib/storage.ts";

const offscreenEvents = new Set<string>([
  MSG.recordingChunk, MSG.recordingCompleteEvent, MSG.recordingErrorEvent,
  MSG.recordingWarningEvent, MSG.recordingStateEvent,
]);

const panelRequests = new Set<string>([
  MSG.captureScreenshot, MSG.overlayReopen, MSG.overlayClose,
  MSG.draftGet, MSG.draftList, MSG.draftDelete, MSG.draftSetAnnotations, MSG.draftUpdateNote,
  MSG.draftSetSummary, MSG.draftSetActive, MSG.draftSetDestination, MSG.draftClearAll,
  MSG.draftExportBundle, MSG.draftImportBundle, MSG.receiptList, MSG.contactSheet,
  MSG.apiTestConnection, MSG.apiSubmitCapture, MSG.apiProcessQueue, MSG.cancelUpload, MSG.apiListTasks,
  MSG.apiConversation, MSG.apiReceiptComments, MSG.apiCreateTaskFromCapture, MSG.apiAttachCapture,
  MSG.recordingStart, MSG.recordingStop, MSG.recordingCancel, MSG.recordingReleaseUnused, MSG.recordingStatusGet,
  MSG.recordingList, MSG.recordingGet, MSG.recordingSetActive, MSG.recordingDelete,
  MSG.recordingSetAnnotations, MSG.recordingUpdateNote, MSG.recordingSetSummary,
  MSG.recordingSetDestination, MSG.apiSubmitRecording, MSG.traceStart, MSG.traceStop,
]);

/** Check Chrome-supplied identity before dispatch; never trust a tab ID from the payload. */
export async function authorizeMessage(
  message: unknown,
  sender: chrome.runtime.MessageSender,
  sessionStorage: StorageAreaLike,
): Promise<boolean> {
  try {
    const runtime = chrome.runtime;
    if (!isRuntimeMessage(message) || !runtime.id || sender.id !== runtime.id || !sender.url) return false;
    if (sender.documentLifecycle && sender.documentLifecycle !== "active") return false;
    const tabId = sender.tab?.id;
    const hasTab = typeof tabId === "number" && Number.isSafeInteger(tabId) && tabId >= 0;
    if (message.type === MSG.traceAction) {
      if (!hasTab || sender.frameId !== 0) return false;
      const url = new URL(sender.url);
      return (url.protocol === "http:" || url.protocol === "https:") && sender.origin === url.origin;
    }

    // URL.origin for chrome-extension: is opaque in some URL implementations.
    if (sender.origin !== `chrome-extension://${runtime.id}`) return false;
    const top = sender.frameId === undefined || sender.frameId === 0;
    if (sender.url === runtime.getURL("sidepanel.html")) return top && !sender.tab && panelRequests.has(message.type);
    if (sender.url === runtime.getURL("offscreen.html")) return top && !sender.tab && offscreenEvents.has(message.type);
    if (sender.url.split("#", 1)[0] !== runtime.getURL("overlay.html") || !hasTab ||
        typeof sender.frameId !== "number" || !Number.isSafeInteger(sender.frameId) || sender.frameId <= 0) return false;
    if (message.type !== MSG.draftGet && message.type !== MSG.draftSetAnnotations &&
        message.type !== MSG.overlayClose) return false;
    if (!isUuidV7(message.draftId) || !isUuidV7(message.grant)) return false;
    const session = (await sessionStorage.get(ACTIVE_SESSION_KEY))[ACTIVE_SESSION_KEY];
    return isRecord(session) && session.schema_version === 1 && session.tab_id === tabId &&
      session.draft_id === message.draftId && session.grant === message.grant;
  } catch {
    return false;
  }
}
