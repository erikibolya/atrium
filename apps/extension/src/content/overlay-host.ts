/**
 * Injected content script (bundled as a classic IIFE). It owns one full-viewport extension-origin
 * iframe inside a shadow root; the annotation editor, screenshot canvas and PAT never run in the
 * page world. The host only mounts/removes the iframe and routes open/close messages from the
 * background service worker.
 */
import { MSG } from "../lib/messages.ts";

const HOST_ID = "atrium-capture-overlay-host";

interface HostState {
  draftId: string | null;
  host: HTMLDivElement | null;
  iframe: HTMLIFrameElement | null;
  previousHtmlOverflow: string;
  previousBodyOverflow: string;
}

(() => {
  const marker = globalThis as { __atriumOverlayHostInstalled?: boolean };
  if (marker.__atriumOverlayHostInstalled) return;
  marker.__atriumOverlayHostInstalled = true;

  const state: HostState = {
    draftId: null,
    host: null,
    iframe: null,
    previousHtmlOverflow: "",
    previousBodyOverflow: "",
  };

  function restoreScroll(): void {
    document.documentElement.style.overflow = state.previousHtmlOverflow;
    document.body.style.overflow = state.previousBodyOverflow;
  }

  function onKey(event: KeyboardEvent): void {
    if (!state.host) return;
    if (event.key === "Tab") return;
    event.stopPropagation();
    event.preventDefault();
  }

  function remove(): void {
    if (state.host) state.host.remove();
    state.host = null;
    state.iframe = null;
    state.draftId = null;
    document.removeEventListener("keydown", onKey, true);
    restoreScroll();
  }

  function open(draftId: string): void {
    if (!draftId) return;
    if (state.host && state.draftId === draftId) {
      state.iframe?.focus();
      return;
    }
    remove();
    state.draftId = draftId;
    state.previousHtmlOverflow = document.documentElement.style.overflow;
    state.previousBodyOverflow = document.body.style.overflow;
    document.documentElement.style.overflow = "hidden";
    document.body.style.overflow = "hidden";

    const host = document.createElement("div");
    host.id = HOST_ID;
    host.dataset.atriumDraftId = draftId;
    host.style.cssText = [
      "position:fixed",
      "inset:0",
      "z-index:2147483647",
      "display:block",
      "margin:0",
      "padding:0",
      "border:0",
      "background:transparent",
    ].join(";");

    // Shadow root keeps the host element out of the page's CSS cascade as far as possible.
    const shadow = host.attachShadow({ mode: "open" });
    const iframe = document.createElement("iframe");
    iframe.src = chrome.runtime.getURL(`overlay.html#draft=${encodeURIComponent(draftId)}`);
    iframe.title = "Atrium Capture annotation overlay";
    iframe.setAttribute("allowtransparency", "false");
    iframe.style.cssText = [
      "width:100%",
      "height:100%",
      "border:0",
      "display:block",
      "background:transparent",
    ].join(";");
    iframe.addEventListener("load", () => iframe.focus());
    shadow.append(iframe);
    document.documentElement.append(host);
    state.host = host;
    state.iframe = iframe;
    document.addEventListener("keydown", onKey, true);
  }

  chrome.runtime.onMessage.addListener((message: unknown, _sender, sendResponse) => {
    if (!message || typeof message !== "object") return false;
    const typed = message as { type?: string; draftId?: string };
    if (typed.type === MSG.hostOpen) {
      open(typeof typed.draftId === "string" ? typed.draftId : "");
      sendResponse({ ok: true, open: Boolean(state.host), draftId: state.draftId });
    } else if (typed.type === MSG.hostClose) {
      if (!typed.draftId || typed.draftId === state.draftId) remove();
      sendResponse({ ok: true, open: Boolean(state.host) });
    } else if (typed.type === MSG.hostStatus) {
      sendResponse({ ok: true, open: Boolean(state.host), draftId: state.draftId });
    }
    return false;
  });
})();
