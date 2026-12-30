import { formatTimecode } from "@atrium/annotations";
import { t, type Language } from "../lib/i18n.ts";
import type { UploadReceipt } from "../lib/offline.ts";
import { redactSecrets } from "../lib/redaction.ts";

// Task metadata can change in place without replacing the upload.
function identity(item?: UploadReceipt) {
  return item && JSON.stringify([item.capture_id, item.round_id, item.draft_id,
    item.created_at, item.kind, item.media]);
}

/** Receives only receipts already filtered for the active connection. */
export class ReceiptHistory {
  private head?: string;
  private selected?: string;
  generation = 0;

  resolve(items: UploadReceipt[], choice?: string) {
    const head = identity(items[0]);
    let index = head === this.head && choice === undefined
      ? items.findIndex(item => identity(item) === this.selected)
      : items.findIndex((_, i) => String(i) === choice);
    if (index < 0) index = 0;
    const item = items[index];
    const selected = identity(item);
    const changed = selected !== this.selected || head !== this.head;
    if (changed) this.generation++;
    this.head = head;
    this.selected = selected;
    return { item, index, changed };
  }
}

export function receiptLabel(item: UploadReceipt, language: Language, token: string): string {
  const date = new Date(item.created_at);
  const time = Number.isFinite(date.getTime())
    ? date.toLocaleString(language, { dateStyle: "short", timeStyle: "medium" }) : "";
  const title = redactSecrets(item.page_title, [token]) || t("draft.untitled", undefined, language);
  return [t(`receipt.${item.kind ?? "unknown"}`, undefined, language), title, time].filter(Boolean).join(" · ");
}

export function videoOverview(item: UploadReceipt): string {
  if (item.kind !== "video") return "";
  const m = item.media;
  return m ? `${formatTimecode(m.duration_ms)} · ${m.width} × ${m.height} · ${Math.ceil(m.size_bytes / 1024)} KiB` : "";
}
