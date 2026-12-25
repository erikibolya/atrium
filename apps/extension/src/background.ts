/**
 * MV3 background service worker: opens the side panel on action click and routes messages
 * through lib/router.ts with Chrome APIs injected. Tokens never leave the background/service
 * worker context except in the Authorization header.
 */
import type { Viewport } from "@atrium/annotations";
import { MSG, isRecord } from "./lib/messages.ts";
import { createRouter, type RouterDeps, type RouterTab } from "./lib/router.ts";
import { IndexedDbRecordingMediaStore } from "./lib/recording-drafts.ts";
import { defaultLocalStorage, defaultSessionStorage } from "./lib/storage.ts";
import {
  RecordingManager,
  type RecordingDebuggerBridge,
  type RecordingOffscreenBridge,
  type RecordingPermissionsBridge,
  type RecordingTabCaptureBridge,
} from "./background/recording.ts";

function chromeApi(): typeof chrome {
  const api = (globalThis as { chrome?: typeof chrome }).chrome;
  if (!api) throw new Error("Chrome extension APIs are unavailable.");
  return api;
}

function tabInfo(tab: chrome.tabs.Tab): RouterTab {
  return { id: tab.id, windowId: tab.windowId, url: tab.url, title: tab.title };
}

async function getActiveTab(tabId?: number): Promise<RouterTab> {
  const api = chromeApi();
  if (typeof tabId === "number") {
    return tabInfo(await api.tabs.get(tabId));
  }
  const tabs = await api.tabs.query({ active: true, lastFocusedWindow: true });
  const tab = tabs[0];
  return tab ? tabInfo(tab) : {};
}

async function captureVisibleTab(windowId: number): Promise<string> {
  const dataUrl = await chromeApi().tabs.captureVisibleTab(windowId, { format: "png" });
  if (typeof dataUrl !== "string" || !dataUrl) throw new Error("No screenshot returned.");
  return dataUrl;
}

async function readViewport(tabId: number): Promise<Viewport> {
  const results = await chromeApi().scripting.executeScript({
    target: { tabId },
    func: () => ({
      width: window.innerWidth,
      height: window.innerHeight,
      device_scale_factor: window.devicePixelRatio || 1,
      scroll_x: window.scrollX,
      scroll_y: window.scrollY,
    }),
  });
  const value = results[0]?.result as Viewport | undefined;
  if (!value || typeof value !== "object") throw new Error("Viewport unavailable.");
  return value;
}

async function injectOverlayHost(tabId: number): Promise<void> {
  await chromeApi().scripting.executeScript({
    target: { tabId },
    files: ["overlay-host.js"],
  });
}

async function sendToTab(tabId: number, message: unknown): Promise<void> {
  await chromeApi().tabs.sendMessage(tabId, message);
}

let extensionVersion = "0.1.0";
try {
  extensionVersion = chromeApi().runtime.getManifest().version;
} catch {
  // manifest unavailable in a bare test harness
}

let offscreenCreated = false;

const recordingPermissions: RecordingPermissionsBridge = {
  contains: (query) => chromeApi().permissions.contains(query as chrome.permissions.Permissions),
  request: (query) => chromeApi().permissions.request(query as chrome.permissions.Permissions),
  remove: (query) => chromeApi().permissions.remove(query as chrome.permissions.Permissions),
};

const recordingOffscreen: RecordingOffscreenBridge = {
  async ensureDocument() {
    const api = chromeApi();
    const hasDocument = (api.offscreen as unknown as { hasDocument?: () => Promise<boolean> }).hasDocument;
    if (typeof hasDocument === "function") {
      if (await hasDocument.call(api.offscreen)) {
        offscreenCreated = true;
        return;
      }
    } else if (offscreenCreated) {
      return;
    }
    try {
      await api.offscreen.createDocument({
        url: "offscreen.html",
        reasons: [api.offscreen.Reason.USER_MEDIA],
        justification: "Record the explicitly user-started tab capture in the offscreen document.",
      });
      offscreenCreated = true;
    } catch (error) {
      const message = error instanceof Error ? error.message : "";
      if (!/single offscreen|already exists/i.test(message)) throw error;
      offscreenCreated = true;
    }
  },
  async closeDocument() {
    const api = chromeApi();
    if (!offscreenCreated) {
      const hasDocument = (api.offscreen as unknown as { hasDocument?: () => Promise<boolean> }).hasDocument;
      if (typeof hasDocument === "function" && !(await hasDocument.call(api.offscreen))) return;
    }
    try {
      await api.offscreen.closeDocument();
    } catch {
      // no document open
    } finally {
      offscreenCreated = false;
    }
  },
  async hasDocument() {
    const api = chromeApi();
    const hasDocument = (api.offscreen as unknown as { hasDocument?: () => Promise<boolean> }).hasDocument;
    if (typeof hasDocument === "function") return Boolean(await hasDocument.call(api.offscreen));
    const runtime = api.runtime as unknown as {
      getContexts?: (filter: { contextTypes: string[] }) => Promise<unknown[]>;
    };
    if (typeof runtime.getContexts === "function") {
      try {
        const contexts = await runtime.getContexts({ contextTypes: ["OFFSCREEN_DOCUMENT"] });
        return contexts.length > 0;
      } catch {
        return offscreenCreated;
      }
    }
    return offscreenCreated;
  },
  async send(message) {
    return chromeApi().runtime.sendMessage(message as never);
  },
};

const recordingTabCapture: RecordingTabCaptureBridge = {
  async getMediaStreamId(tabId) {
    const api = chromeApi();
    const maybe = api.tabCapture.getMediaStreamId({ targetTabId: tabId }) as unknown;
    if (maybe && typeof (maybe as Promise<string>).then === "function") {
      return await (maybe as Promise<string>);
    }
    return await new Promise<string>((resolve, reject) => {
      try {
        api.tabCapture.getMediaStreamId({ targetTabId: tabId }, (streamId: string) => {
          const lastError = api.runtime.lastError;
          if (lastError) reject(new Error(lastError.message ?? "Tab capture failed."));
          else resolve(streamId);
        });
      } catch (error) {
        reject(error);
      }
    });
  },
};

const recordingDebugger: RecordingDebuggerBridge = {
  attach: (target) => chromeApi().debugger.attach(target as chrome.debugger.Debuggee, "1.3"),
  detach: (target) => chromeApi().debugger.detach(target as chrome.debugger.Debuggee),
  sendCommand: (target, method, params) =>
    chromeApi().debugger.sendCommand(target as chrome.debugger.Debuggee, method, params),
  onEvent: (listener) => {
    chromeApi().debugger.onEvent.addListener((source, method, params) => {
      listener(source as { tabId?: number }, method, params);
    });
  },
  onDetach: (listener) => {
    chromeApi().debugger.onDetach.addListener((source, reason) => {
      listener(source as { tabId?: number }, reason);
    });
  },
};

async function injectActionTrace(tabId: number): Promise<void> {
  await chromeApi().scripting.executeScript({
    target: { tabId },
    files: ["action-trace.js"],
  });
}

async function stopActionTrace(tabId: number): Promise<void> {
  try {
    await chromeApi().tabs.sendMessage(tabId, { type: MSG.traceStopInTab });
  } catch {
    // tab/content script may already be gone
  }
}

const storage = defaultLocalStorage();
const sessionStorage = defaultSessionStorage();

const recording = new RecordingManager({
  storage,
  sessionStorage,
  mediaStore: new IndexedDbRecordingMediaStore(),
  permissions: recordingPermissions,
  offscreen: recordingOffscreen,
  tabCapture: recordingTabCapture,
  debugger: recordingDebugger,
  injectActionTrace,
  stopActionTrace,
  getTab: async (tabId) => tabInfo(await chromeApi().tabs.get(tabId)),
  readViewport,
});

const deps: RouterDeps = {
  storage,
  sessionStorage,
  fetchImpl: (input, init) => globalThis.fetch(input, init),
  version: extensionVersion,
  getActiveTab,
  captureVisibleTab,
  readViewport,
  injectOverlayHost,
  sendToTab,
  recording,
};

const router = createRouter(deps);

let queueTimer: ReturnType<typeof setTimeout> | undefined;

function scheduleQueueFlush(nextRetryAt: number | null): void {
  if (queueTimer !== undefined) clearTimeout(queueTimer);
  queueTimer = undefined;
  if (typeof nextRetryAt !== "number" || !Number.isFinite(nextRetryAt)) return;
  const delay = Math.max(1_000, Math.min(nextRetryAt - Date.now(), 60_000));
  queueTimer = setTimeout(() => {
    void flushQueue(false);
  }, delay);
}

/** Best-effort background flush of due offline queue items; failures stay queued/backed off. */
async function flushQueue(retryAll: boolean): Promise<void> {
  try {
    const response = await router.handleMessage({ type: MSG.apiProcessQueue, retryAll });
    if (response.ok && typeof response.next_retry_at === "number") {
      scheduleQueueFlush(response.next_retry_at);
    }
  } catch {
    // Queue flush is best effort; the side panel can retry explicitly.
  }
}

const OFFSCREEN_EVENT_TYPES = new Set<string>([
  MSG.recordingChunk,
  MSG.recordingWarningEvent,
  MSG.recordingCompleteEvent,
  MSG.recordingErrorEvent,
  MSG.recordingStateEvent,
]);

chromeApi().runtime.onMessage.addListener((message, sender, sendResponse) => {
  let normalized: unknown = message;
  if (isRecord(message)) {
    if (OFFSCREEN_EVENT_TYPES.has(String(message.type))) {
      const url = typeof sender?.url === "string" ? sender.url : "";
      const own = chromeApi().runtime.getURL("");
      const fromOffscreen = url.startsWith(own) && url.includes("offscreen.html");
      if (!fromOffscreen) {
        sendResponse({
          ok: false,
          error: { code: "forbidden", message: "Recording events must come from the offscreen document." },
        });
        return false;
      }
    }
    if (message.type === MSG.traceAction && typeof sender?.tab?.id === "number") {
      normalized = { ...message, tabId: sender.tab.id };
    }
  }
  router
    .handleMessage(normalized)
    .then((response) => sendResponse(response))
    .catch(() =>
      sendResponse({
        ok: false,
        error: { code: "failed", message: "Unexpected extension error." },
      }),
    );
  return true;
});

chromeApi().runtime.onConnect?.addListener((port) => {
  if (port.name !== "atrium-sidepanel") return;
  port.onDisconnect.addListener(() => {
    void recording.handlePanelClosed().catch(() => {});
  });
});

chromeApi().tabs.onRemoved?.addListener((tabId) => {
  void recording.handleTabClosed(tabId).catch(() => {});
});

chromeApi().tabs.onUpdated?.addListener((tabId, changeInfo, tab) => {
  if (changeInfo.status === "loading" || typeof changeInfo.url === "string") {
    void recording.handleTabNavigation(tabId, changeInfo.url ?? tab.url).catch(() => {});
  }
});

/** The action icon opens the side panel control deck (never a popup). */
function configureSidePanel(): void {
  try {
    const result = chromeApi().sidePanel?.setPanelBehavior?.({
      openPanelOnActionClick: true,
    });
    if (result && typeof result.catch === "function") result.catch(() => {});
  } catch {
    // Older Chromium builds without sidePanel; minimum_chrome_version covers 116+.
  }
}

function onBoot(): void {
  configureSidePanel();
  void recording.recover().catch(() => {});
  void flushQueue(false);
}

configureSidePanel();
void recording.recover().catch(() => {});
chromeApi().runtime.onInstalled.addListener(onBoot);
chromeApi().runtime.onStartup.addListener(onBoot);
