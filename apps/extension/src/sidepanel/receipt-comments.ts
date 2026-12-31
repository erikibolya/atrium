import { isUuidV7 } from "@atrium/annotations";
import type { Language } from "../lib/i18n.ts";
import { MSG, type MessageResponse, type RuntimeMessage } from "../lib/messages.ts";
import type { UploadReceipt } from "../lib/offline.ts";
import { validCommentBody, type Comment as CommentView } from "../lib/receipt-comments.ts";

const labels = {
  en: {
    target: "Comments on", task: "Task", round: "Round", load: "Show comments",
    refresh: "Refresh comments", more: "Load more comments", body: "New comment (up to 4,000 characters)",
    send: "Post comment", deleted: "Comment deleted", empty: "No comments yet.",
    loading: "Loading comments…", posting: "Posting comment…", posted: "Comment posted.",
    failed: "Could not load comments. Try again.",
    uncertain: "Posting could not be confirmed. Refresh comments and check before posting again.",
    limit: "Shorten your comment to 4,000 characters.", count: "Comments shown",
    reply: "Reply", replying: "Reply to", cancel: "Cancel reply", missing: "Original comment unavailable.",
    sensitive: "Remove secrets or invalid characters before posting.",
    access: "Comment access changed. Refresh to check access.",
  },
  cs: {
    target: "Cíl komentářů", task: "Úkol", round: "Kolo", load: "Zobrazit komentáře",
    refresh: "Obnovit komentáře", more: "Načíst další komentáře", body: "Nový komentář (nejvýše 4 000 znaků)",
    send: "Odeslat komentář", deleted: "Komentář byl smazán", empty: "Zatím žádné komentáře.",
    loading: "Načítám komentáře…", posting: "Odesílám komentář…", posted: "Komentář byl odeslán.",
    failed: "Komentáře se nepodařilo načíst. Zkuste to znovu.",
    uncertain: "Odeslání se nepodařilo potvrdit. Obnovte komentáře a před dalším odesláním je zkontrolujte.",
    limit: "Zkraťte komentář na 4 000 znaků.", count: "Zobrazené komentáře",
    reply: "Odpovědět", replying: "Odpověď na komentář", cancel: "Zrušit odpověď", missing: "Původní komentář není dostupný.",
    sensitive: "Před odesláním odstraňte citlivé údaje nebo neplatné znaky.",
    access: "Přístup ke komentářům se změnil. Ověřte ho obnovením komentářů.",
  },
};

type Page = { items: CommentView[]; next_cursor?: string | null };
type Kind = "task" | "round";
interface Thread {
  request: RuntimeMessage & { targetKind: Kind };
  items: Map<string, CommentView>;
  draft: string;
  edits: number;
  loaded?: boolean;
  cursor?: string | null;
  busy?: "loading" | "posting";
  uncertain?: boolean;
  parentId?: string;
  denied?: boolean;
  notice?: "failed" | "posted";
}

function element<K extends keyof HTMLElementTagNameMap>(tag: K, classes: string, name?: string) {
  const node = document.createElement(tag);
  node.className = classes;
  if (name) node.id = `receipt-comments-${name}`;
  if (tag === "button") node.setAttribute("type", "button");
  return node;
}

export function receiptComments(
  root: HTMLElement,
  send: <T extends object>(message: RuntimeMessage) => Promise<MessageResponse<T>>,
) {
  const targetLabel = element("label", "field-label");
  const target = element("select", "input select", "target");
  targetLabel.setAttribute("for", target.id);
  const load = element("button", "button", "load");
  const list = element("ol", "annotation-list", "list");
  const more = element("button", "button", "more");
  const parent = element("div", "hint comment-reference", "parent");
  const cancel = element("button", "button button--compact", "cancel-reply");
  const bodyLabel = element("label", "field-label");
  const body = element("textarea", "input textarea", "body");
  bodyLabel.setAttribute("for", body.id);
  body.autocomplete = "off";
  const post = element("button", "button button--primary", "send");
  const status = element("p", "status", "status");
  status.setAttribute("role", "status");
  body.setAttribute("aria-describedby", `${parent.id} ${status.id}`);
  load.setAttribute("aria-controls", list.id);
  more.setAttribute("aria-controls", list.id);
  root.classList.add("form-stack");
  root.hidden = true;
  root.replaceChildren(targetLabel, target, load, list, more, parent, cancel, bodyLabel, body, post, status);

  let language: Language = "en";
  let key: string | undefined;
  let threads = new Map<Kind, Thread>();
  let active: Thread | undefined;
  let canPost = false;

  function reference(item: CommentView | undefined) {
    const text = labels[language];
    if (!item || item.deleted || !item.body) return text.missing;
    const chars = Array.from(item.body.trim().replace(/\s+/g, " "));
    return `${text.replying} · ${item.author_display_name}: ${chars.slice(0, 80).join("")}${chars.length > 80 ? "…" : ""}`;
  }

  function controls() {
    const text = labels[language];
    const draft = body.value.trim();
    const tooLong = draft.length > 8000 || [...draft].length > 4000;
    const sensitive = draft !== "" && !tooLong && !validCommentBody(draft);
    const uncertain = active?.uncertain === true;
    const reply = active?.parentId ? active.items.get(active.parentId) : undefined;
    parent.hidden = cancel.hidden = !active?.parentId;
    cancel.disabled = parent.hidden || !!active?.busy;
    parent.textContent = parent.hidden ? "" : reference(reply);
    load.textContent = active?.loaded || uncertain || active?.denied ? text.refresh : text.load;
    load.disabled = !active || !!active.busy;
    more.hidden = !active?.cursor;
    more.disabled = load.disabled || more.hidden || uncertain;
    body.disabled = !canPost;
    post.disabled = !canPost || load.disabled || uncertain || !!active?.denied || !draft || tooLong || sensitive ||
      (!!active?.parentId && (!reply || reply.deleted));
    body.setAttribute("aria-invalid", String(tooLong || sensitive));
    list.setAttribute("aria-busy", String(!!active?.busy));
    const notice = active?.busy ?? (active?.denied ? "access" : active?.notice);
    const message = notice ? text[notice] : active?.loaded && !uncertain
      ? active.items.size ? `${text.count}: ${active.items.size}` : text.empty
      : "";
    status.dataset.tone = uncertain || notice === "failed" || notice === "access" || tooLong || sensitive ? "warn" : "";
    const next = [message, uncertain && !active?.busy && text.uncertain, tooLong && text.limit, sensitive && text.sensitive]
      .filter(Boolean).join(" ");
    if (status.textContent !== next) status.textContent = next;
  }

  function display() {
    const text = labels[language];
    if (body.value !== (active?.draft ?? "")) body.value = active?.draft ?? "";
    list.replaceChildren();
    if (active) {
      const thread = active;
      for (const item of thread.items.values()) {
        const row = element("li", "annotation-row");
        const header = element("div", "hint");
        const date = new Date(item.created_at);
        header.textContent = Number.isFinite(date.getTime())
          ? `${item.author_display_name} · ${date.toLocaleString(language)}` : item.author_display_name;
        const content = element("div", "annotation-note");
        content.style.whiteSpace = "pre-wrap";
        content.textContent = item.deleted ? text.deleted : item.body ?? "";
        row.append(header);
        if (item.parent_id && !item.deleted) {
          const ref = element("div", "hint comment-reference");
          ref.textContent = reference(thread.items.get(item.parent_id));
          row.append(ref);
        }
        row.append(content);
        if (canPost && !item.deleted) {
          const reply = element("button", "button button--compact comment-reply");
          reply.textContent = text.reply;
          reply.setAttribute("aria-label", `${text.replying} · ${item.author_display_name}`);
          reply.addEventListener("click", () => {
            if (thread !== active || thread.busy || thread.items.get(item.id) !== item) return;
            thread.parentId = item.id;
            thread.notice = undefined;
            controls();
            body.focus();
          });
          row.append(reply);
        }
        list.append(row);
      }
    }
    list.hidden = !active?.items.size;
    controls();
  }

  // A denial invalidates every cached target, including an outstanding request
  // on the other tab. Let the user explicitly reread the current thread.
  function checkAccess(thread: Thread, result: MessageResponse<object>) {
    if (result.ok || threads.get(thread.request.targetKind) !== thread) return;
    const { code, status } = result.error;
    if (![401, 403, 404].includes(status ?? 0) &&
        !["not_connected", "host_permission_required", "upload_changed"].includes(code)) return;
    for (const [kind, { request }] of threads) {
      threads.set(kind, { request, items: new Map(), draft: "", edits: 0, denied: true });
    }
    active = threads.get(target.value as Kind);
    display();
  }

  async function request(action: "load" | "more" | "post") {
    const thread = active;
    const posting = action === "post";
    if (!thread || thread.busy || (posting && post.disabled) || (action === "more" && more.disabled)) return;
    const scope = thread.request;
    const edits = thread.edits;
    const belongs = (item: CommentView) => item.project_id === scope.projectId &&
      item.target_kind === scope.targetKind && item.target_id === scope.targetId &&
      typeof item.id === "string" && typeof item.deleted === "boolean" &&
      typeof item.author_display_name === "string" && (item.deleted || typeof item.body === "string");
    thread.busy = posting ? "posting" : "loading";
    controls();
    try {
      if (posting) {
        const { parentId } = thread;
        const result = await send<{ comment: CommentView }>({
          ...scope, body: thread.draft.trim(), ...(parentId && { parentId }),
        });
        checkAccess(thread, result);
        if (!result.ok || !belongs(result.comment) || (result.comment.parent_id ?? undefined) !== parentId) throw new Error();
        thread.items = new Map([[result.comment.id, result.comment], ...thread.items]);
        if (edits === thread.edits) {
          thread.draft = "";
          thread.parentId = undefined;
        }
        thread.notice = "posted";
      } else {
        const result = await send<{ page: Page }>(action === "more" ? { ...scope, cursor: thread.cursor } : scope);
        checkAccess(thread, result);
        if (!result.ok || !result.page.items.every(belongs)) throw new Error();
        if (action === "load") thread.items.clear();
        for (const item of result.page.items) thread.items.set(item.id, item);
        thread.cursor = result.page.next_cursor;
        thread.loaded = true;
        thread.denied = false;
        thread.uncertain = false;
        thread.notice = undefined;
      }
    } catch {
      if (posting) thread.uncertain = true;
      thread.notice = posting ? undefined : "failed";
    } finally {
      thread.busy = undefined;
      // Changing scope discards both thread objects, even when the same receipt returns.
      if (active === thread) display();
    }
  }

  target.addEventListener("change", () => {
    active = threads.get(target.value as Kind);
    display();
  });
  cancel.addEventListener("click", () => {
    if (!active || cancel.disabled) return;
    active.parentId = undefined;
    controls();
    body.focus();
  });
  body.addEventListener("input", () => {
    if (!active) return;
    active.draft = body.value;
    active.edits++;
    if (active.notice === "posted") active.notice = undefined;
    controls();
  });
  load.addEventListener("click", () => void request("load"));
  more.addEventListener("click", () => void request("more"));
  post.addEventListener("click", () => void request("post"));

  return {
    render(receipt: UploadReceipt | undefined, accountId: string | null, locale: Language, writable = true): void {
      const verified = receipt && isUuidV7(accountId) && receipt.account_id === accountId &&
        receipt.server_origin && receipt.server_path && isUuidV7(receipt.project_id) &&
        isUuidV7(receipt.capture_id);
      const next = verified ? JSON.stringify([receipt.server_origin, receipt.server_path, accountId,
        receipt.project_id, receipt.capture_id, receipt.draft_id, receipt.task_id,
        receipt.round_id, receipt.task_round_id, writable]) : undefined;
      if (key === next && language === locale && active) return;
      language = locale;
      canPost = !!verified && writable;
      if (key !== next || !next) {
        key = next;
        threads = new Map();
        if (verified) {
          const add = (targetKind: Kind, targetId?: string | null) => {
            if (!isUuidV7(targetId)) return;
            threads.set(targetKind, {
              request: { type: MSG.apiReceiptComments, accountId, projectId: receipt.project_id,
                captureId: receipt.capture_id, targetKind, targetId },
              items: new Map(), draft: "", edits: 0,
            });
          };
          add("task", receipt.task_id);
          add("round", receipt.task_round_id ?? receipt.round_id);
        }
        active = threads.get("task") ?? threads.get("round");
      }
      root.hidden = !active;
      const text = labels[language];
      targetLabel.textContent = text.target;
      target.replaceChildren(...Array.from(threads.keys(), kind => {
        const option = element("option", "");
        option.value = kind;
        option.textContent = text[kind];
        return option;
      }));
      target.value = active?.request.targetKind ?? "";
      more.textContent = text.more;
      cancel.textContent = text.cancel;
      bodyLabel.textContent = text.body;
      post.textContent = text.send;
      display();
    },
  };
}
