/**
 * MV3 background service worker: opens the side panel on action click and routes messages
 * through lib/router.ts with Chrome APIs injected. Tokens never leave the background/service
 * worker context except in the Authorization header.
 */
import type { Viewport } from "@atrium/annotations";
import { CONFIG_STORAGE_KEY, disconnectConfig, hasOriginPermission, loadConfig, type ConnectionConfig } from "./lib/config.ts";
import { MSG, isRecord } from "./lib/messages.ts";
import { recoverMedia } from "./lib/media-cleanup.ts";
import { RECEIPTS_STORAGE_KEY } from "./lib/offline.ts";
import { createRouter, type RouterDeps, type RouterTab } from "./lib/router.ts";
import { IndexedDbRecordingMediaStore } from "./lib/recording-drafts.ts";
import { defaultLocalStorage, defaultSessionStorage } from "./lib/storage.ts";
import { authorizeMessage } from "./background/message-source.ts";
import { createQueueScheduler } from "./background/queue-scheduler.ts";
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
  await chromeApi().tabs.sendMessage(tabId, message, { frameId: 0 });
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
    chromeApi().debugger?.onEvent?.addListener((source, method, params) => {
      listener(source as { tabId?: number }, method, params);
    });
  },
  onDetach: (listener) => {
    chromeApi().debugger?.onDetach?.addListener((source, reason) => {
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
    await sendToTab(tabId, { type: MSG.traceStopInTab });
  } catch {
    // tab/content script may already be gone
  }
}

function registerWorker(api: typeof chrome) {
  for (const area of [api.storage?.local, api.storage?.session]) {
    try {
      void area?.setAccessLevel?.({ accessLevel: "TRUSTED_CONTEXTS" })?.catch(() => {});
    } catch {
      // Some Chromium variants do not implement storage access controls.
    }
  }
  if (!api.runtime || !api.storage?.local || !api.storage.session) return;
  const storage = defaultLocalStorage();
  const sessionStorage = defaultSessionStorage();
  const panels = new Set<chrome.runtime.Port>();
  let panelConnected: (() => void) | undefined;
  // An MV3 restart drops the old ports. Only a new, validated port can
  // notify this worker if the last panel closes. A message reply is not proof.
  async function hasRecordingPanel(): Promise<boolean> {
    if (panels.size) return true;
    await new Promise<void>(resolve => {
      const finish = () => {
        clearTimeout(timeout);
        if (panelConnected === finish) panelConnected = undefined;
        resolve();
      };
      const timeout = setTimeout(finish, 1000);
      panelConnected = finish;
      void api.runtime.sendMessage({ type: MSG.recordingReconnect }).catch(finish);
    });
    return panels.size > 0;
  }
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
    hasRecordingPanel,
    getTab: async (tabId) => tabInfo(await api.tabs.get(tabId)),
    readViewport,
  });
  const deps: RouterDeps = {
    uploadsChanged() {
      // Only invalidate. Each panel asks for its own verified scope.
      for (const panel of panels) {
        try { panel.postMessage({ type: MSG.uploadsChanged }); } catch { /* closing panel */ }
      }
    },
    storage,
    sessionStorage,
    fetchImpl: (input, init) => globalThis.fetch(input, init),
    hasOriginPermission,
    version: extensionVersion,
    getActiveTab,
    captureVisibleTab,
    readViewport,
    injectOverlayHost,
    sendToTab,
    recording,
  };
  const router = createRouter(deps);
  const scheduler = createQueueScheduler({
    storage,
    alarms: api.alarms?.onAlarm ? api.alarms : undefined,
    flush: () => router.handleMessage({ type: MSG.apiProcessQueue, retryAll: false }),
  });
  api.alarms?.onAlarm?.addListener(scheduler.onAlarm);
  api.storage.onChanged?.addListener(scheduler.onChanged);
  api.storage.onChanged?.addListener((changes, area) => {
    if (area === "local" && (CONFIG_STORAGE_KEY in changes || RECEIPTS_STORAGE_KEY in changes)) {
      router.invalidateContactSheets();
    }
    if (area === "local" && CONFIG_STORAGE_KEY in changes) {
      router.invalidateUploads(changes[CONFIG_STORAGE_KEY]?.newValue as ConnectionConfig | undefined);
    }
  });
  // The operator can revoke a grant in Chrome while the panel is closed.
  // Re-read the current pairing: removing a retired grant may fire after
  // a replacement server has been saved. A permissions API error alone
  // should block transport without deleting the user's configuration.
  async function checkGrant() {
    const config = await loadConfig(storage);
    if (config.token && !(await hasOriginPermission(config.server_url))) {
      router.invalidateUploads();
      await disconnectConfig(storage, config);
    }
  }
  api.permissions?.onRemoved?.addListener(removed => {
    if (!removed.origins?.length) return;
    router.invalidateContactSheets();
    router.revokeUploadOrigins(removed.origins);
    void checkGrant().catch(() => {});
  });

  api.runtime.onMessage?.addListener((message, sender, sendResponse) => {
    // Leave the response channel to the offscreen recorder.
    if (isRecord(message) && (message.type === MSG.offscreenRecordingStart ||
        message.type === MSG.offscreenRecordingStop || message.type === MSG.offscreenRecordingCancel)) return false;
    void authorizeMessage(message, sender, sessionStorage).then(async allowed => {
      if (!allowed) {
        return { ok: false, error: { code: "forbidden", message: "Unauthorized message source." } };
      }
      const request = isRecord(message) && message.type === MSG.traceAction
        ? { ...message, tabId: sender.tab?.id } : message;
      return router.handleMessage(request);
    }).then(sendResponse, () => sendResponse({
      ok: false, error: { code: "failed", message: "Unexpected extension error." },
    }));
    return true;
  });

  api.runtime.onConnect?.addListener(port => {
    const sender = port.sender;
    if (port.name !== "atrium-sidepanel" || !sender || sender.tab ||
        !api.runtime.id || sender.id !== api.runtime.id ||
        sender.origin !== `chrome-extension://${api.runtime.id}` ||
        !sender.url || sender.url !== api.runtime.getURL?.("sidepanel.html") ||
        (sender.frameId !== undefined && sender.frameId !== 0) ||
        (sender.documentLifecycle && sender.documentLifecycle !== "active")) return;
    panels.add(port);
    panelConnected?.();
    port.onDisconnect.addListener(() => {
      if (panels.delete(port) && !panels.size) void recording.handlePanelClosed().catch(() => {});
    });
  });

  api.tabs?.onRemoved?.addListener(tabId => {
    void router.releaseTab(tabId).catch(() => {});
    void recording.handleTabClosed(tabId).catch(() => {});
  });
  api.tabs?.onUpdated?.addListener((tabId, changeInfo) => {
    if (changeInfo.status === "loading" || typeof changeInfo.url === "string") {
      void router.releaseTab(tabId).catch(() => {});
      void recording.handleTabNavigation(tabId, changeInfo.url, changeInfo.status === "loading").catch(() => {});
    }
  });

  // The automatic panel toggle consumes the toolbar action before Chromium
  // grants activeTab. Open synchronously from the action's user gesture, so
  // capture works without persistent site access, including on a second tab.
  api.action?.onClicked?.addListener(tab => {
    void api.sidePanel.open({ windowId: tab.windowId }).catch(() => {});
  });

  function onBoot() {
    configureSidePanel();
    void checkGrant().catch(() => {});
    void recording.recover().catch(() => {});
    void recoverMedia(storage, recording.mediaStore, sessionStorage).catch(() => {});
    void scheduler.reconcile();
  }
  api.runtime.onInstalled?.addListener(onBoot);
  api.runtime.onStartup?.addListener(onBoot);
  onBoot();
}

/** Clear the persisted automatic toggle on upgrades as well as fresh installs. */
function configureSidePanel(): void {
  try {
    const result = chromeApi().sidePanel?.setPanelBehavior?.({
      openPanelOnActionClick: false,
    });
    if (result && typeof result.catch === "function") result.catch(() => {});
  } catch {
    // Older Chromium builds without sidePanel; minimum_chrome_version covers 116+.
  }
}

if (globalThis.chrome) registerWorker(globalThis.chrome);
