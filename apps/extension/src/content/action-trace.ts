/**
 * Minimal isolated content script injected only after the user explicitly starts trace capture.
 * It reports click/key action timestamps to the background service worker:
 *   - keystrokes are NEVER read, stored or sent (keydown only reports `{kind:"key"}`);
 *   - click targets are reduced to tag + sanitized id (no text, values, labels or page data);
 *   - no storage, config, network or DOM modification runs in the page.
 * Listeners are removed when the background sends `atrium.trace.stopInTab`.
 */
import { MSG } from "../lib/messages.ts";

(() => {
  const marker = globalThis as { __atriumActionTraceInstalled?: boolean };
  if (marker.__atriumActionTraceInstalled) return;
  marker.__atriumActionTraceInstalled = true;

  const allowedTag = /^[a-z][a-z0-9-]{0,31}$/;
  const allowedIdChars = /[^A-Za-z0-9_-]/g;

  function safeTarget(target: EventTarget | null): string | undefined {
    if (!target || typeof target !== "object") return undefined;
    const element = target as { tagName?: unknown; id?: unknown };
    const tag = typeof element.tagName === "string" ? element.tagName.toLowerCase() : "";
    if (!allowedTag.test(tag)) return undefined;
    const id =
      typeof element.id === "string" && element.id
        ? element.id.replace(allowedIdChars, "").slice(0, 40)
        : "";
    return id ? `${tag}#${id}` : tag;
  }

  function report(message: { kind: "click" | "key"; target?: string }): void {
    try {
      const runtime = (globalThis as { chrome?: typeof chrome }).chrome?.runtime;
      if (!runtime?.sendMessage) return;
      const result = runtime.sendMessage({ type: MSG.traceAction, ...message }) as unknown;
      if (result && typeof (result as Promise<unknown>).catch === "function") {
        (result as Promise<unknown>).catch(() => {});
      }
    } catch {
      // Extension context may be gone after navigation; never surface page errors.
    }
  }

  const onClick = (event: MouseEvent): void => {
    const target = safeTarget(event.target);
    report({ kind: "click", ...(target ? { target } : {}) });
  };

  const onKeyDown = (event: KeyboardEvent): void => {
    if (event.repeat) return;
    // Never include event.key/code or target text: keystroke suppression by construction.
    report({ kind: "key" });
  };

  const cleanup = (): void => {
    document.removeEventListener("click", onClick, true);
    document.removeEventListener("keydown", onKeyDown, true);
    document.removeEventListener("atrium-action-trace-stop", cleanup, true);
    marker.__atriumActionTraceInstalled = false;
  };

  document.addEventListener("click", onClick, true);
  document.addEventListener("keydown", onKeyDown, true);
  document.addEventListener("atrium-action-trace-stop", cleanup, true);

  try {
    const runtime = (globalThis as { chrome?: typeof chrome }).chrome?.runtime;
    runtime?.onMessage?.addListener((message: unknown, _sender, sendResponse) => {
      if (!message || typeof message !== "object") return false;
      const typed = message as { type?: string };
      if (typed.type === MSG.traceStopInTab) {
        cleanup();
        sendResponse({ ok: true, stopped: true });
        return false;
      }
      return false;
    });
  } catch {
    // Minimal fallback: listeners stay until navigation if runtime APIs are unavailable.
  }
})();
