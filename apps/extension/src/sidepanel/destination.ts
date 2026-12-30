import type { TaskSummary } from "../lib/api.ts";
import type { intakeAccess } from "../lib/config.ts";
import type { LocalDraft } from "../lib/destination.ts";
import { t, type Language } from "../lib/i18n.ts";
import { taskSelectOptions } from "../lib/sidepanel-model.ts";
import { taskDetails } from "./task-details.ts";

type View = {
  projectId: string | null;
  tasks: readonly TaskSummary[];
  busy: boolean;
  loading: boolean;
  language: Language;
  access: ReturnType<typeof intakeAccess>;
};

const unavailable = "unavailable";

export function taskMenu(select: HTMLSelectElement, receipt = false) {
  let list: readonly TaskSummary[] | undefined;
  let locale: Language | undefined;
  let placeholder = false;
  return (view: View, taskId: string | null, missing = false) => {
    const { tasks, language } = view;
    // Keep an open keyboard selection intact on unrelated storage updates.
    if (list !== tasks || language !== locale || missing !== placeholder) {
      list = tasks;
      locale = language;
      placeholder = missing;
      const options = taskSelectOptions(tasks, taskId).map(option => {
        const element = document.createElement("option");
        element.value = option.id;
        element.textContent = option.id ? option.label :
          t(receipt ? "destination.select" : "destination.noTask", undefined, language);
        return element;
      });
      if (missing) {
        const option = document.createElement("option");
        option.value = unavailable;
        option.textContent = t("destination.unavailable", undefined, language);
        option.disabled = true;
        options.unshift(option);
      }
      select.replaceChildren(...options);
    }
    const value = missing ? unavailable : taskId ?? "";
    if (select.value !== value) select.value = value;
    select.disabled = view.busy || !view.projectId || view.loading || (!tasks.length && !missing);
  };
}

export function destinationWarning(view: View, draft: LocalDraft) {
  if (draft.project_id !== null && draft.project_id !== view.projectId) return "destination.otherProject";
  if (draft.task_id && !view.access.attach && view.access.capture) return "destination.detach";
  if (draft.task_id && (draft.project_id !== view.projectId ||
      !view.tasks.some(item => item.id === draft.task_id))) return "destination.missingTask";
  return null;
}

/** Each draft card owns its task choice and optional follow-up action.
 * The existing task is durable. A request to create a new task is one-shot. */
export function draftDestination(
  byId: <T extends HTMLElement>(id: string) => T,
  prefix: "" | "record-",
  current: () => LocalDraft | null,
) {
  const root = byId(`${prefix}task-destination`);
  const select = byId<HTMLSelectElement>(`${prefix}task-select`);
  const menu = taskMenu(select);
  const warning = byId(`${prefix}task-warning`);
  const create = byId<HTMLInputElement>(`${prefix}create-task-checkbox`);
  const fields = byId(`${prefix}create-task-fields`);
  const title = byId<HTMLInputElement>(`${prefix}task-title-input`);
  const details = taskDetails(byId(`${prefix}task-details`), title, prefix ? "record-detail-status" : "draft-status");
  let owner: string | undefined;
  let initialized = false;

  function reset() {
    create.checked = false;
    fields.hidden = true;
    details.reset();
    initialized = false;
    owner = undefined;
  }

  function render(view: View, pending?: { taskId: string | null }) {
    const draft = current();
    root.hidden = !view.projectId || !draft;
    const key = draft?.draft_id;
    if (key !== owner || root.hidden || draft?.task_id || !view.access.create) reset();
    owner = key;
    const problem = draft && !root.hidden && !pending ? destinationWarning(view, draft) : null;
    const task = pending ? pending.taskId : draft?.task_id;
    menu(view, root.hidden ? null : task ?? null, Boolean(problem));
    const message = problem ? t(view.loading ? "destination.loadingTasks" : problem, undefined, view.language) : "";
    if (warning.textContent !== message) warning.textContent = message;
    create.disabled = root.hidden || !view.access.create || view.busy || !!pending || !!problem || !!task;
    details.render(view.language, create.checked, create.disabled);
    fields.hidden = !create.checked;
    select.disabled ||= root.hidden || create.checked || !view.access.capture;
    select.setAttribute("aria-busy", String(Boolean(pending) || view.loading));
  }

  function toggle(view: View, token: string, pending: ReadonlyMap<string, string>) {
    if (create.disabled) create.checked = false;
    const draft = current();
    if (create.checked && draft && !initialized) {
      details.suggest(draft, token, pending);
      initialized = true;
    }
    render(view);
  }

  return { current, select, details, create, reset, render, toggle };
}
