import { t, type Language } from "../lib/i18n.ts";
import { interruptedUpload, replayHold, REPLAY_WINDOW_MS, type QueueItem } from "../lib/offline.ts";
import { uploadStatusLabel } from "../lib/sidepanel-model.ts";
import type { UploadProgress } from "../lib/messages.ts";

const expiryTimers = new WeakMap<HTMLElement, number>();

/** Render only items belonging to this connection. Keys stay in closures, never in the DOM. */
export function renderQueueItems(
  container: HTMLElement, items: QueueItem[], titles: ReadonlyMap<string, string>,
  language: Language, busy: boolean, cancel: (item: QueueItem) => void,
  refresh: () => void,
  actions?: {
    active: ReadonlyMap<string, UploadProgress>;
    stop: (progress: UploadProgress) => void;
    retry: (item: QueueItem) => void;
    retryDisabled?: (draftId: string) => boolean;
  },
): void {
  window.clearTimeout(expiryTimers.get(container));
  expiryTimers.delete(container);
  const now = Date.now();
  let nextExpiry = Infinity;
  const fragment = document.createDocumentFragment();
  for (const item of items) {
    const hold = replayHold(item, now);
    if (hold !== "expired" && hold !== "unverified") {
      nextExpiry = Math.min(nextExpiry, Date.parse(item.created_at) + REPLAY_WINDOW_MS);
    }
    const row = document.createElement("div");
    row.className = "queue-item";
    const title = document.createElement("strong");
    title.textContent = titles.get(item.draft_id) || t("draft.untitled", undefined, language);
    const detail = document.createElement("p");
    const progress = actions?.active.get(item.draft_id);
    detail.setAttribute("role", "status");
    detail.className = hold ? "queue-note" : "hint";
    detail.textContent = progress ? t(`upload.${progress.phase}`, undefined, language) : hold
      ? t(`settings.hold.${hold}`, undefined, language)
      : interruptedUpload(item) ? t("upload.interrupted", undefined, language)
      : uploadStatusLabel(item.status, language);
    row.append(title, detail);
    if (actions && (progress || !hold || hold === "cancelled")) {
      const action = document.createElement("button");
      action.type = "button";
      action.className = "button button--compact";
      action.textContent = t(progress ? "upload.cancel" : "upload.retry", undefined, language);
      action.setAttribute("aria-label", `${action.textContent}: ${title.textContent}`);
      action.disabled = !progress && (busy || !!actions.retryDisabled?.(item.draft_id));
      action.addEventListener("click", () => progress ? actions.stop(progress) : actions.retry(item));
      row.append(action);
    }
    if (progress || hold === "cancelled") {
      fragment.append(row);
      continue;
    }
    const button = document.createElement("button");
    button.type = "button";
    button.className = "button button--compact";
    button.disabled = busy;
    const reset = () => {
      button.textContent = t("settings.queueCancel", undefined, language);
      button.classList.remove("is-armed");
    };
    reset();
    button.addEventListener("click", () => {
      if (button.classList.contains("is-armed")) {
        reset();
        cancel(item);
        return;
      }
      button.classList.add("is-armed");
      button.textContent = t("settings.queueConfirm", undefined, language);
      window.setTimeout(reset, 4000);
    });
    row.append(button);
    fragment.append(row);
  }
  container.replaceChildren(fragment);
  container.hidden = items.length === 0;
  // Expiry need not cause a storage event. Refresh the panel only; never process uploads here.
  if (Number.isFinite(nextExpiry)) {
    expiryTimers.set(container, window.setTimeout(refresh, nextExpiry - now));
  }
}
