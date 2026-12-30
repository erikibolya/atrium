/**
 * Injected content script (bundled as a classic IIFE). It owns one full-viewport extension-origin
 * iframe inside a shadow root; the annotation editor, screenshot canvas and PAT never run in the
 * page world. The host only mounts/removes the iframe and routes open/close messages from the
 * background service worker.
 */
import { isUuidV7 } from "@atrium/annotations";
import { MSG, isRuntimeMessage } from "../lib/messages.ts";

const HOST_ID = "atrium-capture-overlay-host";

interface HostState {
  draftId: string;
  grant: string;
  host: HTMLDivElement;
  iframe: HTMLIFrameElement;
  restore: () => void;
}

(() => {
  const marker = globalThis as { __atriumOverlayHostInstalled?: boolean };
  if (marker.__atriumOverlayHostInstalled) return;
  marker.__atriumOverlayHostInstalled = true;

  let state: HostState | null = null;

  function remove(): void {
    const previous = state;
    state = null;
    previous?.restore();
  }

  function open(draftId: string, grant: string): void {
    if (state?.host.isConnected && state.draftId === draftId && state.grant === grant) {
      state.iframe.focus({ preventScroll: true });
      return;
    }
    remove();
    const previousFocus = document.activeElement;
    const host = document.createElement("div");
    host.id = HOST_ID;
    host.style.cssText = [
      "all:initial",
      "position:fixed",
      "inset:0",
      "z-index:2147483647",
      "display:block",
      "margin:0",
      "padding:0",
      "border:0",
      "background:transparent",
    ].join(" !important;") + " !important";

    // Shadow root keeps the host element out of the page's CSS cascade as far as possible.
    const shadow = host.attachShadow({ mode: "closed" });
    const iframe = document.createElement("iframe");
    iframe.referrerPolicy = "no-referrer";
    iframe.src = `${chrome.runtime.getURL("overlay.html")}#draft=${draftId}&grant=${grant}`;
    iframe.title = "Atrium Capture annotation overlay";
    iframe.setAttribute("allowtransparency", "false");
    iframe.style.cssText = [
      "width:100%",
      "height:100%",
      "border:0",
      "display:block",
      "background:transparent",
    ].join(";");
    const focus = () => {
      if (state?.iframe === iframe && host.isConnected) iframe.focus({ preventScroll: true });
    };
    iframe.addEventListener("load", focus);
    shadow.append(iframe);
    // Capture both longhands, including !important, before the first change.
    const overflow = [document.documentElement, document.body].filter(Boolean).flatMap(({ style }) =>
      ["overflow-x", "overflow-y"].map(name => ({
        style, name, value: style.getPropertyValue(name), priority: style.getPropertyPriority(name),
      })),
    );
    const observer = new MutationObserver(() => {
      if (state?.host === host && !host.isConnected) remove();
    });
    const onFocus = (event: FocusEvent) => {
      if (event.target !== host) focus();
    };
    document.documentElement.append(host);
    state = {
      draftId, grant, host, iframe,
      restore() {
        observer.disconnect();
        document.removeEventListener("focusin", onFocus, true);
        window.removeEventListener("pagehide", remove);
        host.remove();
        for (const { style, name, value, priority } of overflow) {
          if (style.getPropertyValue(name) === "hidden") style.setProperty(name, value, priority);
        }
        if (previousFocus && "focus" in previousFocus) (previousFocus as HTMLElement).focus({ preventScroll: true });
      },
    };
    observer.observe(document.documentElement, { childList: true });
    for (const { style, name } of overflow) style.setProperty(name, "hidden", "important");
    document.addEventListener("focusin", onFocus, true);
    window.addEventListener("pagehide", remove);
    focus();
  }

  chrome.runtime.onMessage.addListener((message: unknown, sender, sendResponse) => {
    if (sender.id !== chrome.runtime.id || sender.tab || !isRuntimeMessage(message)) return false;
    if (message.type === MSG.hostOpen) {
      if (!isUuidV7(message.draftId) || !isUuidV7(message.grant)) return false;
      open(message.draftId, message.grant);
    } else if (message.type === MSG.hostClose) {
      if ((message.draftId === undefined || message.draftId === state?.draftId) &&
          (message.grant === undefined || message.grant === state?.grant)) remove();
    } else if (message.type !== MSG.hostStatus) return false;
    sendResponse({ ok: true, open: Boolean(state?.host.isConnected) });
    return false;
  });
})();
