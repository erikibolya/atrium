import { MSG, type MessageResponse, type RuntimeMessage } from "../lib/messages.ts";
import { t, type Language } from "../lib/i18n.ts";
import type { Conversation, Question } from "../lib/api.ts";
import type { UploadReceipt } from "../lib/offline.ts";

type Submission = { request: Question; input?: { revision: number; value: string } };

function receiptKey(receipt: UploadReceipt) {
  return JSON.stringify([receipt.server_origin, receipt.server_path, receipt.account_id,
    receipt.project_id, receipt.capture_id, receipt.draft_id]);
}

// No chat content in extension storage. The existing receipt supplies the identity on reopen.
export function bindDiscussion(send: <T extends object>(message: RuntimeMessage) => Promise<MessageResponse<T>>) {
  const field = (id: string) => document.getElementById(`chat-${id}`) as HTMLInputElement;
  const panel = field("panel"), log = field("log"), status = field("status");
  const question = field("question"), doc = field("documentation"), criteria = field("criteria"), approve = field("approve");
  let scope: { projectId: string; captureId: string; accountId: string | null } | undefined;
  let activeReceipt: string | undefined;
  let source = "", language: Language = "en", generation = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let retry: Submission | undefined;
  let revision = 0;
  question.addEventListener("input", () => { revision++; });
  function close() {
    generation++;
    clearTimeout(timer);
    panel.hidden = field("review").hidden = true;
    field("open").hidden = !scope;
    approve.checked = false;
    source = question.value = doc.value = criteria.value = log.textContent = status.textContent = "";
    retry = undefined;
  }
  async function load(submission?: Submission) {
    if (!scope) return;
    const current = ++generation;
    panel.hidden = false;
    field("open").hidden = field("retry").hidden = true;
    field("send").disabled = field("draft").disabled = approve.disabled = true;
    approve.checked = false;
    const response = await send<{ view: Conversation }>({ type: MSG.apiConversation, ...scope, request: submission?.request });
    if (generation !== current) return;
    let pending = false;
    if (response.ok && response.view.project_id === scope.projectId && response.view.capture_id === scope.captureId) {
      const input = submission?.input;
      if (input && input.revision === revision && input.value === question.value) question.value = "";
      retry = undefined;
      const turns = response.view.turns;
      log.textContent = turns.map(turn => [turn.question, turn.answer].filter(Boolean).join("\n")).join("\n\n");
      const draft = [...turns].reverse().find(turn => turn.documentation && turn.acceptance_criteria);
      if (draft && draft.turn_id !== source) {
        source = draft.turn_id;
        doc.value = draft.documentation!;
        criteria.value = draft.acceptance_criteria!;
        field("review").hidden = false;
      }
      const last = turns.at(-1);
      const code = last?.status;
      pending = code === "queued" || code === "running";
      status.textContent = !code || code === "completed" ? "" : t(
        code === "queued" || code === "running" || code === "cancelled" || code === "unsupported_image" || code === "budget" ? `chat.${code}` : "chat.unavailable", undefined, language);
      if (pending) timer = setTimeout(() => void load(), 1500);
      else if (last && code !== "completed" && code !== "cancelled") {
        retry = { request: { question: last.question, draft: last.draft, request_id: crypto.randomUUID() } };
        field("retry").hidden = false;
      }
    } else {
      retry = submission;
      status.textContent = t("chat.unavailable", undefined, language);
      field("retry").hidden = false;
    }
    field("send").disabled = field("draft").disabled = approve.disabled = pending;
  }
  field("open").addEventListener("click", () => void load());
  field("close").addEventListener("click", close);
  field("retry").addEventListener("click", () => void load(retry));
  for (const action of ["send", "draft"]) field(action).addEventListener("click", () => {
    const draft = action === "draft";
    if (!draft && !question.value.trim()) return;
    void load({
      request: { question: question.value.trim() || t("chat.draft", undefined, language), draft, request_id: crypto.randomUUID() },
      input: { revision, value: question.value },
    });
  });
  for (const element of [doc, criteria]) element.addEventListener("input", () => { approve.checked = false; });
  return {
    render(latest: UploadReceipt | undefined, accountId: string | null, locale: Language) {
      language = locale;
      const next = latest && !latest.task_id ? receiptKey(latest) : undefined;
      if (!next || next !== activeReceipt || scope?.accountId !== accountId) {
        activeReceipt = next;
        scope = latest && next ? { accountId, projectId: latest.project_id, captureId: latest.capture_id } : undefined;
        close();
      }
    },
    approval(latest: UploadReceipt) {
      if (!scope || latest.task_id || activeReceipt !== receiptKey(latest) || !source || panel.hidden || !approve.checked || approve.disabled) return {};
      return { ...scope, approvedDraft: { turn_id: source, documentation: doc.value, acceptance_criteria: criteria.value } };
    },
  };
}
