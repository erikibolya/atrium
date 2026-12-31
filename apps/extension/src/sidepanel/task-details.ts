import { formatTimecode } from "@atrium/annotations";
import type { LocalDraft } from "../lib/destination.ts";
import { t, type Language, type MessageKey } from "../lib/i18n.ts";
import { redactSecrets } from "../lib/redaction.ts";
import { suggestedTaskTitle } from "../lib/sidepanel-model.ts";
import { MAX_TASK_TEXT, parseTaskFields, type TaskFields } from "../lib/task-fields.ts";

/** Separate, in-memory forms for a screenshot, a recording and the newest
 * receipt. Use native disclosure and labels to keep the panel keyboard-friendly. */
export function taskDetails(root: HTMLDetailsElement, title: HTMLInputElement, statusId: string) {
  const labels = new Map<HTMLElement, MessageKey>();
  const summary = document.createElement("summary");
  labels.set(summary, "task.details");
  const group = document.createElement("div");
  group.className = "form-stack";
  const row = document.createElement("div");
  row.className = "task-options";
  const tip = (key: MessageKey) => {
    const hint = document.createElement("p");
    hint.className = "hint";
    labels.set(hint, key);
    return hint;
  };
  const clipped = tip("task.clipped");
  clipped.hidden = true;
  const field = <T extends "input" | "textarea">(tag: T, name: string, key: MessageKey) => {
    const label = document.createElement("label");
    label.className = "field";
    const caption = document.createElement("span");
    caption.className = "field-label";
    labels.set(caption, key);
    const input = document.createElement(tag);
    input.id = root.id.replace(/details$/, name);
    input.className = "input";
    input.autocomplete = "off";
    label.append(caption, input);
    (tag === "input" ? row : group).append(label);
    return input;
  };
  group.append(tip("task.review"));
  const description = field("textarea", "description", "task.description");
  const acceptanceCriteria = field("textarea", "criteria", "task.criteria");
  description.rows = acceptanceCriteria.rows = 3;
  // HTML maxlength counts UTF-16 code units; the API counts Unicode scalars.
  description.maxLength = acceptanceCriteria.maxLength = MAX_TASK_TEXT * 2;
  const priority = field("input", "priority", "task.priority");
  priority.type = "text";
  priority.maxLength = 8;
  priority.placeholder = "0";
  const roleKey = field("input", "role", "task.role");
  roleKey.maxLength = 64;
  roleKey.spellcheck = false;
  const roleTip = tip("task.roleHint");
  roleTip.id = `${roleKey.id}-hint`;
  group.append(clipped, row, roleTip);
  root.append(summary, group);
  const controls = { title, description, acceptanceCriteria, priority, roleKey };
  for (const control of Object.values(controls)) {
    control.setAttribute("aria-describedby", control === roleKey ? `${roleTip.id} ${statusId}` : statusId);
    control.addEventListener("input", () => control.removeAttribute("aria-invalid"));
  }
  let locale: Language | undefined;
  function render(language: Language, visible: boolean, busy: boolean) {
    if (language !== locale) {
      locale = language;
      for (const [element, key] of labels) element.textContent = t(key, undefined, language);
      roleKey.placeholder = t("task.defaultRole", undefined, language);
    }
    root.hidden = !visible;
    for (const control of Object.values(controls)) control.disabled = !visible || busy;
  }

  function reset() {
    for (const control of Object.values(controls)) {
      control.value = "";
      control.removeAttribute("aria-invalid");
    }
    root.open = false;
    clipped.hidden = true;
  }

  function suggest(draft: LocalDraft, token: string, pending: ReadonlyMap<string, string>) {
    const clean = (key: string, value: string) =>
      redactSecrets((pending.get(`${draft.draft_id}:${key}`) ?? value).trim(), [token]);
    const notes: string[] = [];
    let remaining = MAX_TASK_TEXT;
    let first = "";
    for (const [index, annotation] of draft.annotations.entries()) {
      const note = clean(annotation.id, annotation.note ?? "");
      if (!note) continue;
      first ||= note;
      const time = annotation.time && ("at_ms" in annotation.time ? annotation.time.at_ms : annotation.time.start_ms);
      const line = `#${index + 1}${time == null ? "" : ` · ${formatTimecode(time)}`}: ${note}`;
      const size = [...line].length + Number(notes.length > 0);
      if (size > remaining) {
        clipped.hidden = false;
        break;
      }
      remaining -= size;
      notes.push(line);
    }
    description.value = clean("summary", draft.summary);
    title.value = suggestedTaskTitle({
      summary: description.value || first, page_title: redactSecrets(draft.page_title, [token]),
    }, locale);
    acceptanceCriteria.value = notes.join("\n");
    root.open = !!(description.value || notes.length);
  }

  function read(token: string, approved: boolean, report: (message: string) => void): TaskFields | null {
    const value = priority.value.trim();
    const parsed = parseTaskFields({
      title: title.value, description: description.value, acceptanceCriteria: acceptanceCriteria.value,
      priority: !value ? undefined : /^-?\d+$/.test(value) ? Number(value) : NaN,
      roleKey: roleKey.value, approvedDraft: approved || undefined,
    }, token);
    const invalid = (key: keyof TaskFields, message: MessageKey) => {
      if (key !== "title") root.open = true;
      controls[key].setAttribute("aria-invalid", "true");
      report(t(message, undefined, locale));
      controls[key].focus();
      return null;
    };
    for (const control of Object.values(controls)) control.removeAttribute("aria-invalid");
    if ("error" in parsed) return invalid(parsed.field, parsed.error);
    for (const key of ["title", "description", "acceptanceCriteria"] as const) {
      if (controls[key].value.trim() !== (parsed.data[key] ?? "")) return invalid(key, "task.sensitive");
    }
    return parsed.data;
  }

  function restore(data: TaskFields) {
    reset();
    title.value = data.title;
    description.value = data.description ?? "";
    acceptanceCriteria.value = data.acceptanceCriteria ?? "";
    priority.value = String(data.priority ?? "");
    roleKey.value = data.roleKey ?? "";
    root.open = true;
  }

  return { render, reset, suggest, restore, read };
}
