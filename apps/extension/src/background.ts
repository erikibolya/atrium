/**
 * MV3 background service worker: opens the side panel on action click and routes messages
 * through lib/router.ts with Chrome APIs injected. Tokens never leave the background/service
 * worker context except in the Authorization header.
 */
import type { Viewport } from "@atrium/annotations";
import { createRouter, type RouterDeps, type RouterTab } from "./lib/router.ts";
import { defaultLocalStorage, defaultSessionStorage } from "./lib/storage.ts";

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

const deps: RouterDeps = {
  storage: defaultLocalStorage(),
  sessionStorage: defaultSessionStorage(),
  fetchImpl: (input, init) => globalThis.fetch(input, init),
  getActiveTab,
  captureVisibleTab,
  readViewport,
  injectOverlayHost,
  sendToTab,
};

const router = createRouter(deps);

chromeApi().runtime.onMessage.addListener((message, _sender, sendResponse) => {
  router
    .handleMessage(message)
    .then((response) => sendResponse(response))
    .catch(() =>
      sendResponse({
        ok: false,
        error: { code: "failed", message: "Unexpected extension error." },
      }),
    );
  return true;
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

configureSidePanel();
chromeApi().runtime.onInstalled.addListener(configureSidePanel);
chromeApi().runtime.onStartup.addListener(configureSidePanel);
