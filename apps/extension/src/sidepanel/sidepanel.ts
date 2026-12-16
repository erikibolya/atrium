/**
 * Atrium Capture side panel control deck: connection (server URL + scoped PAT), bounded
 * project/role/task destination selection, screenshot capture trigger, local draft list with
 * panel notes, redacted upload with offline queue/backoff, task intake from capture, offline
 * export/import and settings. Drafts live in chrome.storage.local; all server requests are routed
 * through the background service worker and the PAT is never rendered back into the UI.
 */
import type { Annotation, CaptureDraft } from "@atrium/annotations";
import type { ConnectionTestResult, TaskSummary } from "../lib/api.ts";
import {
  configForDisplay,
  disconnectConfig,
  loadConfig,
  removeOriginPermission,
  requestOriginPermission,
  saveConfig,
  setSelectedProject,
  type ConnectionConfig,
} from "../lib/config.ts";
import {
  DRAFTS_STORAGE_KEY,
  MAX_LOCAL_DRAFTS,
  activeDraft,
  loadDraftStore,
  type DraftStore,
} from "../lib/drafts.ts";
import {
  describeError,
  getLanguage,
  loadLanguage,
  setLanguage,
  t,
  type Language,
  type MessageKey,
} from "../lib/i18n.ts";
import { MSG, type MessageResponse, type RuntimeMessage } from "../lib/messages.ts";
import {
  QUEUE_STORAGE_KEY,
  RECEIPTS_STORAGE_KEY,
  loadQueueStore,
  loadReceiptStore,
  queueItemForDraft,
  type QueueStore,
  type ReceiptStore,
  type UploadReceipt,
} from "../lib/offline.ts";
import { CONFIG_STORAGE_KEY } from "../lib/config.ts";
import { redactSecrets } from "../lib/redaction.ts";
import {
  connectionStatusModel,
  connectErrorMessage,
  draftBadgeModel,
  draftCountLabel,
  draftListItemLabel,
  draftMetaLabel,
  projectRoleLabel,
  projectSelectOptions,
  queueSummaryModel,
  receiptSummaryLines,
  shapeBadge,
  shapeLabel,
  suggestedTaskTitle,
  taskSelectOptions,
  uploadStatusLabel,
  validateConnectInput,
} from "../lib/sidepanel-model.ts";

const THEME_STORAGE_KEY = "atrium:theme";
const THEMES = ["atrium-dark", "atrium-light", "atrium-brand", "atrium-high-contrast"] as const;
type ThemeId = (typeof THEMES)[number];

function normalizeTheme(value: unknown): ThemeId {
  if (value === "light") return "atrium-light";
  if (value === "dark") return "atrium-dark";
  return (THEMES as readonly string[]).includes(String(value)) ? (value as ThemeId) : "atrium-dark";
}

function byId<T extends HTMLElement>(id: string): T {
  const element = document.getElementById(id);
  if (!element) throw new Error(`Missing element #${id}`);
  return element as T;
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : "Unexpected error.";
}

// ------------------------------------------------------------------ elements

const serverInput = byId<HTMLInputElement>("server-url");
const patInput = byId<HTMLInputElement>("pat-token");
const connectionForm = byId<HTMLFormElement>("connection-form");
const connectButton = byId<HTMLButtonElement>("connect-button");
const disconnectButton = byId<HTMLButtonElement>("disconnect-button");
const connectionStatus = byId<HTMLParagraphElement>("connection-status");
const connectionPill = byId<HTMLSpanElement>("connection-pill");
const connectionSummary = byId<HTMLSpanElement>("connection-summary");
const profileSummary = byId<HTMLDivElement>("profile-summary");
const profileLine = byId<HTMLParagraphElement>("profile-line");
const profileScopes = byId<HTMLParagraphElement>("profile-scopes");

const projectSelect = byId<HTMLSelectElement>("project-select");
const projectRole = byId<HTMLParagraphElement>("project-role");
const taskSelect = byId<HTMLSelectElement>("task-select");
const tasksStatus = byId<HTMLParagraphElement>("tasks-status");
const createTaskCheckbox = byId<HTMLInputElement>("create-task-checkbox");
const createTaskFields = byId<HTMLLabelElement>("create-task-fields");
const taskTitleInput = byId<HTMLInputElement>("task-title-input");

const tabContext = byId<HTMLParagraphElement>("tab-context");
const captureButton = byId<HTMLButtonElement>("capture-button");
const captureStatus = byId<HTMLParagraphElement>("capture-status");

const draftCard = byId<HTMLElement>("draft-card");
const draftList = byId<HTMLDivElement>("draft-list");
const draftMeta = byId<HTMLSpanElement>("draft-meta");
const draftStatusBadge = byId<HTMLSpanElement>("draft-status-badge");
const draftContext = byId<HTMLParagraphElement>("draft-context");
const draftOfflineNote = byId<HTMLParagraphElement>("draft-offline-note");
const draftQueueNote = byId<HTMLParagraphElement>("draft-queue-note");
const annotationList = byId<HTMLDivElement>("annotation-list");
const annotationEmpty = byId<HTMLParagraphElement>("annotation-empty");
const draftSummary = byId<HTMLTextAreaElement>("draft-summary");
const reopenButton = byId<HTMLButtonElement>("reopen-overlay");
const submitButton = byId<HTMLButtonElement>("submit-capture");
const discardButton = byId<HTMLButtonElement>("discard-draft");
const draftStatus = byId<HTMLParagraphElement>("draft-status");

const receiptCard = byId<HTMLElement>("receipt-card");
const receiptLine = byId<HTMLParagraphElement>("receipt-line");
const receiptTaskTitle = byId<HTMLInputElement>("receipt-task-title");
const receiptCreateTask = byId<HTMLButtonElement>("receipt-create-task");
const receiptAttachTask = byId<HTMLButtonElement>("receipt-attach-task");
const receiptStatus = byId<HTMLParagraphElement>("receipt-status");

const languageSelect = byId<HTMLSelectElement>("language-select");
const themeSelect = byId<HTMLSelectElement>("theme-select");
const exportBundleButton = byId<HTMLButtonElement>("export-bundle");
const importFileInput = byId<HTMLInputElement>("import-file");
const importLabel = byId<HTMLLabelElement>("import-label");
const clearDraftsButton = byId<HTMLButtonElement>("clear-drafts");
const queueSummary = byId<HTMLParagraphElement>("queue-summary");
const retryQueueButton = byId<HTMLButtonElement>("retry-queue");
const settingsStatus = byId<HTMLParagraphElement>("settings-status");

const statusBarText = byId<HTMLSpanElement>("status-bar-text");
const statusBarVersion = byId<HTMLSpanElement>("status-bar-version");

// ------------------------------------------------------------------ state

interface TasksError {
  code: string;
  message: string;
  status?: number;
}

interface State {
  config: ConnectionConfig;
  store: DraftStore;
  queue: QueueStore;
  receipts: ReceiptStore;
  tasks: TaskSummary[];
  tasksProjectId: string | null;
  tasksLoading: boolean;
  tasksError: TasksError | null;
  busy: boolean;
  listSignature: string;
  discardArmed: boolean;
  clearArmed: boolean;
  discardTimer: number | undefined;
  clearTimer: number | undefined;
  language: Language;
  theme: ThemeId;
}

const state: State = {
  config: {
    schema_version: 1,
    server_url: "http://127.0.0.1:8080",
    token: "",
    connected: false,
    connected_at: null,
    project_id: null,
    profile: null,
    projects: [],
  },
  store: { schema_version: 1, active_draft_id: null, drafts: [] },
  queue: { schema_version: 1, items: [] },
  receipts: { schema_version: 1, receipts: [] },
  tasks: [],
  tasksProjectId: null,
  tasksLoading: false,
  tasksError: null,
  busy: false,
  listSignature: "",
  discardArmed: false,
  clearArmed: false,
  discardTimer: undefined,
  clearTimer: undefined,
  language: "en",
  theme: "atrium-dark",
};

async function send<T extends object>(message: RuntimeMessage): Promise<MessageResponse<T>> {
  try {
    return (await chrome.runtime.sendMessage(message)) as MessageResponse<T>;
  } catch (error) {
    return {
      ok: false,
      error: {
        code: "extension_error",
        message: redactSecrets(errorMessage(error)),
      },
    };
  }
}

function setStatus(element: HTMLElement, text: string, tone?: "ok" | "warn" | "error"): void {
  element.textContent = text;
  if (tone) element.dataset.tone = tone;
  else delete element.dataset.tone;
}

// ------------------------------------------------------------------ i18n + theme

function applyTranslations(): void {
  const language = state.language;
  document.documentElement.lang = language;
  document.title = t("app.name", undefined, language);
  document.querySelectorAll<HTMLElement>("[data-i18n]").forEach((element) => {
    const key = element.dataset.i18n as MessageKey | undefined;
    if (key) element.textContent = t(key, undefined, language);
  });
  document.querySelectorAll<HTMLElement>("[data-i18n-placeholder]").forEach((element) => {
    const key = element.dataset.i18nPlaceholder as MessageKey | undefined;
    if (key) (element as HTMLInputElement | HTMLTextAreaElement).placeholder = t(key, undefined, language);
  });
  document.querySelectorAll<HTMLElement>("[data-i18n-title]").forEach((element) => {
    const key = element.dataset.i18nTitle as MessageKey | undefined;
    if (key) element.title = t(key, undefined, language);
  });
  document.querySelectorAll<HTMLElement>("[data-i18n-aria-label]").forEach((element) => {
    const key = element.dataset.i18nAriaLabel as MessageKey | undefined;
    if (key) element.setAttribute("aria-label", t(key, undefined, language));
  });
  languageSelect.value = language;
  projectSelect.setAttribute("aria-label", t("project.label", undefined, language));
  taskSelect.setAttribute("aria-label", t("destination.task", undefined, language));
}

function applyTheme(theme: unknown): void {
  const resolved = normalizeTheme(theme);
  state.theme = resolved;
  document.documentElement.dataset.atriumTheme = resolved;
  document.documentElement.style.colorScheme = resolved === "atrium-light" ? "light" : "dark";
  try {
    localStorage.setItem(THEME_STORAGE_KEY, resolved);
  } catch {
    // localStorage may be unavailable in locked-down profiles
  }
  themeSelect.value = resolved;
  try {
    window.dispatchEvent(new CustomEvent("atrium:theme-change", { detail: resolved }));
  } catch {
    // CustomEvent unavailable in bare harnesses
  }
}

// ------------------------------------------------------------------ connection

function renderConnection(): void {
  const model = connectionStatusModel(state.config, state.language);
  connectionPill.textContent = model.text;
  connectionPill.className = model.className;
  connectionSummary.textContent = model.summary;
  disconnectButton.hidden = !state.config.token;
  patInput.placeholder = state.config.token
    ? t("conn.tokenSavedPlaceholder", undefined, state.language)
    : t("conn.tokenPlaceholder", undefined, state.language);
  const display = configForDisplay(state.config);
  if (display.connected && display.profile) {
    profileSummary.hidden = false;
    const name = display.profile.display_name || display.profile.account_id || "Atrium";
    const email = display.profile.email || "";
    profileLine.textContent = email
      ? t("conn.profileLine", { name, email }, state.language)
      : name;
    const scopesText = display.profile.scopes.length > 0 ? display.profile.scopes.join(", ") : "—";
    profileScopes.textContent =
      t("conn.scopes", { scopes: scopesText }, state.language) +
      (display.profile.read_only ? ` (${t("conn.readOnly", undefined, state.language)})` : "");
  } else {
    profileSummary.hidden = true;
    profileLine.textContent = "";
    profileScopes.textContent = "";
  }
}

function renderProjectSelect(): void {
  const options = projectSelectOptions(state.config, state.language);
  const fragment = document.createDocumentFragment();
  const placeholder = document.createElement("option");
  placeholder.value = "";
  placeholder.textContent = options.length === 0 ? t("project.noProjects", undefined, state.language) : t("project.select", undefined, state.language);
  fragment.append(placeholder);
  for (const option of options) {
    const element = document.createElement("option");
    element.value = option.id;
    element.textContent = option.role ? `${option.label} · ${option.role}` : option.label;
    fragment.append(element);
  }
  projectSelect.replaceChildren(fragment);
  projectSelect.value = state.config.project_id ?? "";
  projectSelect.disabled = state.busy || !state.config.connected || options.length === 0;
  const selected = state.config.projects.find((project) => project.id === state.config.project_id);
  projectRole.textContent =
    options.length === 0
      ? t("project.noProjects", undefined, state.language)
      : projectRoleLabel(selected, state.language);
}

function renderTaskSelect(): void {
  const draft = activeDraft(state.store);
  const selectedTaskId = draft?.task_id ?? null;
  const tasks = state.tasksProjectId === state.config.project_id ? state.tasks : [];
  const fragment = document.createDocumentFragment();
  const none = document.createElement("option");
  none.value = "";
  none.textContent = t("destination.noTask", undefined, state.language);
  fragment.append(none);
  for (const option of taskSelectOptions(tasks, selectedTaskId)) {
    if (!option.id) continue;
    const element = document.createElement("option");
    element.value = option.id;
    element.textContent = option.label;
    fragment.append(element);
  }
  if (selectedTaskId && !tasks.some((task) => task.id === selectedTaskId)) {
    const fallback = document.createElement("option");
    fallback.value = selectedTaskId;
    fallback.textContent = selectedTaskId;
    fragment.append(fallback);
  }
  taskSelect.replaceChildren(fragment);
  taskSelect.value = selectedTaskId ?? "";
  taskSelect.disabled =
    state.busy ||
    !state.config.connected ||
    !state.config.project_id ||
    (tasks.length === 0 && !selectedTaskId);
  if (state.tasksLoading) {
    tasksStatus.textContent = t("destination.loadingTasks", undefined, state.language);
  } else if (state.tasksError) {
    tasksStatus.textContent = t(
      "destination.tasksUnavailable",
      { message: describeError(state.tasksError, state.language) },
      state.language,
    );
  } else if (state.config.connected && state.config.project_id && state.tasksProjectId === state.config.project_id) {
    tasksStatus.textContent = t("destination.tasksLoaded", { count: tasks.length }, state.language);
  } else {
    tasksStatus.textContent = "";
  }
}

function renderDestination(): void {
  renderProjectSelect();
  renderTaskSelect();
  createTaskFields.hidden = !createTaskCheckbox.checked;
}

// ------------------------------------------------------------------ capture + drafts

function buildAnnotationRow(draftId: string, annotation: Annotation): HTMLElement {
  const language = state.language;
  const row = document.createElement("div");
  row.className = "annotation-row";
  row.dataset.annotationId = annotation.id;

  const head = document.createElement("div");
  head.className = "annotation-row__head";

  const badge = document.createElement("span");
  badge.className = "annotation-badge";
  badge.textContent = shapeBadge(annotation);

  const kind = document.createElement("span");
  kind.className = "annotation-kind";
  kind.textContent = shapeLabel(annotation, language);

  const swatch = document.createElement("span");
  swatch.className = "annotation-swatch";
  swatch.style.setProperty("--annotation-color", annotation.style.color);
  swatch.title = annotation.style.color;

  head.append(badge, kind, swatch);

  const textarea = document.createElement("textarea");
  textarea.className = "input textarea annotation-note";
  textarea.rows = 2;
  textarea.maxLength = 4000;
  textarea.placeholder = t("draft.notePlaceholder", undefined, language);
  textarea.value = annotation.note ?? "";
  textarea.setAttribute("aria-label", t("draft.noteAria", { shape: shapeLabel(annotation, language) }, language));
  textarea.addEventListener("change", () => {
    void saveNote(draftId, annotation.id, textarea.value);
  });

  row.append(head, textarea);
  return row;
}

async function saveNote(draftId: string, annotationId: string, note: string): Promise<void> {
  setStatus(draftStatus, t("draft.savingNote", undefined, state.language));
  const response = await send<{ draft: CaptureDraft }>({
    type: MSG.draftUpdateNote,
    draftId,
    annotationId,
    note,
  });
  if (!response.ok) {
    setStatus(draftStatus, describeError(response.error, state.language), "error");
    return;
  }
  setStatus(draftStatus, t("draft.noteSaved", undefined, state.language), "ok");
}

function renderDraftList(): void {
  const active = activeDraft(state.store);
  const fragment = document.createDocumentFragment();
  for (const draft of state.store.drafts) {
    const queueItem = queueItemForDraft(state.queue, draft.draft_id);
    const button = document.createElement("button");
    button.type = "button";
    button.className = "draft-list__item";
    button.setAttribute("role", "listitem");
    const isActive = active?.draft_id === draft.draft_id;
    button.classList.toggle("is-active", isActive);
    button.setAttribute("aria-pressed", isActive ? "true" : "false");
    button.dataset.draftId = draft.draft_id;
    button.textContent =
      draftListItemLabel(draft, queueItem, state.language) +
      (isActive ? ` · ${t("draft.selected", undefined, state.language)}` : "");
    button.addEventListener("click", () => {
      void selectDraft(draft.draft_id);
    });
    fragment.append(button);
  }
  draftList.replaceChildren(fragment);
}

function renderDraft(): void {
  const language = state.language;
  renderDraftList();
  const draft = activeDraft(state.store);
  if (!draft) {
    draftCard.hidden = true;
    annotationList.replaceChildren();
    state.listSignature = "";
    statusBarText.textContent = t("footer.noDrafts", undefined, language);
    updateControls();
    return;
  }
  draftCard.hidden = false;
  const queueItem = queueItemForDraft(state.queue, draft.draft_id);
  const badge = draftBadgeModel(draft, queueItem, language);
  draftStatusBadge.textContent = badge.label;
  draftStatusBadge.className = badge.className;
  draftMeta.textContent = draftMetaLabel(draft, language);
  draftContext.textContent = t(
    "draft.context",
    { title: draft.page_title || t("draft.untitled", undefined, language), url: draft.url },
    language,
  );
  draftContext.title = draft.url;
  if (state.config.connected) {
    draftOfflineNote.classList.add("is-connected");
    draftOfflineNote.textContent = t("draft.connectedNote", undefined, language);
  } else {
    draftOfflineNote.classList.remove("is-connected");
    draftOfflineNote.textContent = t("draft.offlineNote", undefined, language);
  }
  if (queueItem) {
    draftQueueNote.hidden = false;
    draftQueueNote.textContent =
      t("draft.queueNote", { status: uploadStatusLabel(queueItem.status, language) }, language) +
      (queueItem.last_error ? ` — ${queueItem.last_error}` : "");
  } else {
    draftQueueNote.hidden = true;
    draftQueueNote.textContent = "";
  }

  const signature = `${draft.draft_id}:${language}:${draft.annotations
    .map((annotation) => `${annotation.id}:${annotation.type}:${annotation.type === "pin" ? annotation.number : ""}`)
    .join("|")}`;
  if (signature !== state.listSignature) {
    state.listSignature = signature;
    annotationList.replaceChildren(
      ...draft.annotations.map((annotation) => buildAnnotationRow(draft.draft_id, annotation)),
    );
  } else {
    const rows = annotationList.querySelectorAll<HTMLElement>(".annotation-row");
    draft.annotations.forEach((annotation, index) => {
      const row = rows[index];
      const textarea = row?.querySelector<HTMLTextAreaElement>("textarea");
      if (textarea && document.activeElement !== textarea && textarea.value !== (annotation.note ?? "")) {
        textarea.value = annotation.note ?? "";
      }
    });
  }
  annotationEmpty.hidden = draft.annotations.length > 0;
  if (document.activeElement !== draftSummary && draftSummary.value !== draft.summary) {
    draftSummary.value = draft.summary;
  }
  statusBarText.textContent = draftCountLabel(state.store.drafts.length, MAX_LOCAL_DRAFTS, language);
  if (draft.upload_state === "failed" && draft.last_error && !draftStatus.textContent) {
    setStatus(
      draftStatus,
      t("draft.lastUploadFailed", { message: draft.last_error }, language),
      "error",
    );
  }
  if (createTaskCheckbox.checked && document.activeElement !== taskTitleInput && !taskTitleInput.value.trim()) {
    taskTitleInput.value = suggestedTaskTitle(draft, language);
  }
  updateControls();
}

function renderReceipt(): void {
  const latest = state.receipts.receipts[0];
  if (!latest) {
    receiptCard.hidden = true;
    receiptLine.textContent = "";
    return;
  }
  receiptCard.hidden = false;
  const lines = receiptSummaryLines(latest, state.language);
  receiptLine.textContent = [lines.capture, lines.round, lines.task].filter(Boolean).join(" · ");
  receiptCard.dataset.captureId = latest.capture_id;
  if (document.activeElement !== receiptTaskTitle && !receiptTaskTitle.value.trim()) {
    receiptTaskTitle.value = latest.page_title || t("receipt.taskTitlePlaceholder", undefined, state.language);
  }
}

function renderQueue(): void {
  const model = queueSummaryModel(state.queue, Date.now(), state.language);
  queueSummary.textContent = model.text;
  retryQueueButton.disabled = state.busy || !state.config.connected || !model.retryEnabled;
}

function updateControls(): void {
  const draft = activeDraft(state.store);
  connectButton.disabled = state.busy;
  disconnectButton.disabled = state.busy;
  captureButton.disabled = state.busy;
  reopenButton.disabled = state.busy || !draft;
  discardButton.disabled = state.busy || !draft;
  submitButton.disabled = state.busy || !draft || !state.config.connected;
  submitButton.title = state.config.connected ? "" : t("error.notConnected", undefined, state.language);
  createTaskCheckbox.disabled = state.busy;
  taskTitleInput.disabled = state.busy;
  exportBundleButton.disabled = state.busy;
  importLabel.setAttribute("aria-disabled", state.busy ? "true" : "false");
  importFileInput.disabled = state.busy;
  clearDraftsButton.disabled = state.busy || state.store.drafts.length === 0;
  receiptCreateTask.disabled = state.busy || !state.config.connected || state.receipts.receipts.length === 0;
  receiptAttachTask.disabled = state.busy || !state.config.connected || state.receipts.receipts.length === 0;
  if (!state.busy) {
    renderProjectSelect();
    renderTaskSelect();
  }
}

function renderAll(): void {
  renderConnection();
  renderDestination();
  renderDraft();
  renderReceipt();
  renderQueue();
  updateControls();
}

function setBusy(value: boolean): void {
  state.busy = value;
  updateControls();
}

// ------------------------------------------------------------------ connection actions

async function refreshTasks(): Promise<void> {
  if (!state.config.connected || !state.config.project_id) {
    state.tasks = [];
    state.tasksProjectId = null;
    state.tasksError = null;
    state.tasksLoading = false;
    renderDestination();
    return;
  }
  const projectId = state.config.project_id;
  state.tasksLoading = true;
  state.tasksError = null;
  renderDestination();
  const response = await send<{ tasks: TaskSummary[] }>({
    type: MSG.apiListTasks,
    projectId,
  });
  state.tasksLoading = false;
  if (!response.ok) {
    state.tasks = [];
    state.tasksProjectId = projectId;
    state.tasksError = {
      code: response.error.code,
      message: response.error.message,
      ...(response.error.status !== undefined ? { status: response.error.status } : {}),
    };
  } else {
    state.tasks = response.tasks;
    state.tasksProjectId = projectId;
    state.tasksError = null;
  }
  renderDestination();
  updateControls();
}

async function processQueue(retryAll: boolean, announce = false): Promise<boolean> {
  if (!state.config.connected || state.busy) return false;
  if (!retryAll && state.queue.items.length === 0) return false;
  if (announce) setStatus(settingsStatus, t("settings.processingQueue", undefined, state.language));
  const response = await send<{
    processed: number;
    sent: string[];
    failed: number;
    remaining: number;
    next_retry_at: number | null;
  }>({ type: MSG.apiProcessQueue, retryAll });
  state.store = await loadDraftStore();
  state.queue = await loadQueueStore();
  state.receipts = await loadReceiptStore();
  state.listSignature = "";
  renderAll();
  if (!response.ok) {
    if (announce) setStatus(settingsStatus, describeError(response.error, state.language), "error");
    return false;
  }
  if (announce) {
    setStatus(
      settingsStatus,
      response.sent.length > 0
        ? t("settings.queueSummaryReady", { count: state.queue.items.length }, state.language)
        : queueSummaryModel(state.queue, Date.now(), state.language).text,
      response.sent.length > 0 ? "ok" : undefined,
    );
  }
  return true;
}

async function handleConnect(): Promise<void> {
  if (state.busy) return;
  const language = state.language;
  let validated;
  try {
    validated = validateConnectInput({
      serverUrl: serverInput.value.trim(),
      token: patInput.value.trim(),
      savedToken: state.config.token,
      savedServerUrl: state.config.server_url,
    });
  } catch (error) {
    setStatus(connectionStatus, connectErrorMessage(error, language), "error");
    return;
  }
  setBusy(true);
  try {
    let granted = false;
    try {
      // Must be the first await in the click/submit gesture for chrome.permissions.request.
      granted = await requestOriginPermission(validated.serverUrl);
    } catch (error) {
      setStatus(connectionStatus, connectErrorMessage(error, language), "error");
      return;
    }
    if (!granted) {
      const origin = new URL(validated.serverUrl).origin;
      setStatus(
        connectionStatus,
        t("conn.hostPermissionRequired", { origin }, language),
        "warn",
      );
      return;
    }
    try {
      state.config = await saveConfig({
        server_url: validated.serverUrl,
        token: validated.token,
        connected: false,
      });
    } catch (error) {
      setStatus(connectionStatus, connectErrorMessage(error, language), "error");
      return;
    }
    serverInput.value = state.config.server_url;
    patInput.value = "";
    renderConnection();
    setStatus(connectionStatus, t("conn.checking", undefined, language));
    // Token stays in background storage; the message carries no token.
    const response = await send<{ result: ConnectionTestResult }>({
      type: MSG.apiTestConnection,
    });
    state.config = await loadConfig();
    if (!response.ok) {
      renderConnection();
      setStatus(
        connectionStatus,
        t("conn.savedUnverified", { message: describeError(response.error, language) }, language),
        "error",
      );
      return;
    }
    state.listSignature = "";
    renderAll();
    await refreshTasks();
    void processQueue(false);
    const projects = response.result.projects;
    const selected = state.config.projects.find((project) => project.id === state.config.project_id);
    const host = new URL(state.config.server_url).host;
    const projectPart = selected ? ` — ${selected.name}` : "";
    const countKey = projects.length === 1 ? "conn.connectedTo" : "conn.connectedToMany";
    setStatus(
      connectionStatus,
      t(countKey, { host, project: projectPart, count: projects.length }, language),
      "ok",
    );
  } catch (error) {
    setStatus(connectionStatus, errorMessage(error), "error");
  } finally {
    setBusy(false);
    renderAll();
  }
}

async function handleDisconnect(): Promise<void> {
  if (state.busy) return;
  setBusy(true);
  const previousUrl = state.config.server_url;
  try {
    state.config = await disconnectConfig();
    state.tasks = [];
    state.tasksProjectId = null;
    state.tasksError = null;
    patInput.value = "";
    try {
      await removeOriginPermission(previousUrl);
    } catch {
      // permission may already be gone
    }
    renderAll();
    setStatus(connectionStatus, t("conn.disconnectedStatus", undefined, state.language), "ok");
  } catch (error) {
    setStatus(connectionStatus, errorMessage(error), "error");
  } finally {
    setBusy(false);
  }
}

// ------------------------------------------------------------------ destination actions

async function handleProjectChange(): Promise<void> {
  if (state.busy) return;
  const projectId = projectSelect.value || null;
  try {
    state.config = await setSelectedProject(projectId);
  } catch (error) {
    setStatus(connectionStatus, connectErrorMessage(error, state.language), "error");
    renderAll();
    return;
  }
  state.tasks = [];
  state.tasksProjectId = null;
  state.tasksError = null;
  const draft = activeDraft(state.store);
  if (draft) {
    const response = await send<{ draft: CaptureDraft }>({
      type: MSG.draftSetDestination,
      draftId: draft.draft_id,
      projectId,
    });
    if (response.ok) {
      state.store = await loadDraftStore();
    }
  }
  renderAll();
  await refreshTasks();
}

async function handleTaskChange(): Promise<void> {
  if (state.busy) return;
  const draft = activeDraft(state.store);
  if (!draft) return;
  const response = await send<{ draft: CaptureDraft }>({
    type: MSG.draftSetDestination,
    draftId: draft.draft_id,
    taskId: taskSelect.value || null,
  });
  if (!response.ok) {
    setStatus(draftStatus, describeError(response.error, state.language), "error");
    return;
  }
  state.store = await loadDraftStore();
  state.listSignature = "";
  renderDraft();
  renderTaskSelect();
}

// ------------------------------------------------------------------ capture + draft actions

async function refreshTabContext(): Promise<void> {
  const language = state.language;
  try {
    const [tab] = await chrome.tabs.query({ active: true, lastFocusedWindow: true });
    if (!tab) {
      tabContext.textContent = t("capture.noActiveTab", undefined, language);
      return;
    }
    const url = tab.url ?? "";
    const title = tab.title ?? t("draft.untitled", undefined, language);
    if (/^https?:\/\//i.test(url)) {
      tabContext.textContent = `${title} — ${url}`;
      tabContext.title = url;
    } else {
      tabContext.textContent = t("capture.unsupportedPage", undefined, language);
      tabContext.title = url;
    }
  } catch {
    tabContext.textContent = t("capture.tabUnavailable", undefined, language);
  }
}

async function reloadState(): Promise<void> {
  const [config, store, queue, receipts] = await Promise.all([
    loadConfig(),
    loadDraftStore(),
    loadQueueStore(),
    loadReceiptStore(),
  ]);
  state.config = config;
  state.store = store;
  state.queue = queue;
  state.receipts = receipts;
  serverInput.value = config.server_url;
}

async function handleCapture(): Promise<void> {
  if (state.busy) return;
  setBusy(true);
  setStatus(captureStatus, t("capture.capturing", undefined, state.language));
  try {
    const response = await send<{ draft: CaptureDraft; overlayOpen: boolean }>({
      type: MSG.captureScreenshot,
    });
    if (!response.ok) {
      setStatus(captureStatus, describeError(response.error, state.language), "error");
      return;
    }
    await reloadState();
    state.listSignature = "";
    draftStatus.textContent = "";
    state.listSignature = "";
    renderAll();
    if (response.overlayOpen) {
      setStatus(captureStatus, t("capture.overlayOpened", undefined, state.language), "ok");
    } else {
      setStatus(captureStatus, t("capture.draftSavedOverlayFailed", undefined, state.language), "warn");
    }
    if (createTaskCheckbox.checked && !taskTitleInput.value.trim()) {
      taskTitleInput.value = suggestedTaskTitle(activeDraft(state.store), state.language);
    }
  } catch (error) {
    setStatus(captureStatus, errorMessage(error), "error");
  } finally {
    setBusy(false);
  }
}

async function selectDraft(draftId: string): Promise<void> {
  if (state.busy) return;
  const response = await send<{ store: DraftStore }>({ type: MSG.draftSetActive, draftId });
  if (!response.ok) {
    setStatus(draftStatus, describeError(response.error, state.language), "error");
    return;
  }
  state.store = response.store;
  state.listSignature = "";
  draftStatus.textContent = "";
  renderDraft();
  renderTaskSelect();
}

async function handleReopen(): Promise<void> {
  const draft = activeDraft(state.store);
  if (!draft || state.busy) return;
  setBusy(true);
  setStatus(draftStatus, t("draft.openingOverlay", undefined, state.language));
  try {
    const response = await send<{ overlayOpen: boolean }>({
      type: MSG.overlayReopen,
      draftId: draft.draft_id,
    });
    if (!response.ok) {
      setStatus(draftStatus, describeError(response.error, state.language), "error");
      return;
    }
    setStatus(draftStatus, t("draft.overlayOpened", undefined, state.language), "ok");
  } finally {
    setBusy(false);
  }
}

async function handleSubmit(): Promise<void> {
  const draft = activeDraft(state.store);
  if (!draft || state.busy) return;
  const language = state.language;
  const createTask = createTaskCheckbox.checked;
  const title = taskTitleInput.value.trim();
  if (createTask && !title) {
    setStatus(draftStatus, t("destination.taskRequired", undefined, language), "warn");
    taskTitleInput.focus();
    return;
  }
  const selectedTaskId = taskSelect.value || draft.task_id || null;
  const description = draft.summary || undefined;
  setBusy(true);
  setStatus(draftStatus, t("draft.sending", undefined, language));
  try {
    const response = await send<{
      result: { capture_id: string; round_id: string | null };
      draft_id: string;
      receipt: UploadReceipt;
    }>({
      type: MSG.apiSubmitCapture,
      draftId: draft.draft_id,
      ...(state.config.project_id ? { projectId: state.config.project_id } : {}),
      taskId: createTask ? null : selectedTaskId,
    });
    await reloadState();
    state.listSignature = "";
    draftStatus.textContent = "";
    renderAll();
    if (!response.ok) {
      setStatus(draftStatus, describeError(response.error, language), "error");
      return;
    }
    setStatus(captureStatus, t("capture.sent", undefined, language), "ok");
    if (createTask) {
      const taskResponse = await send<{ result: { task_id: string; task_title: string } }>({
        type: MSG.apiCreateTaskFromCapture,
        captureId: response.result.capture_id,
        title,
        ...(description ? { description } : {}),
      });
      state.receipts = await loadReceiptStore();
      if (taskResponse.ok) {
        setStatus(
          draftStatus,
          t("receipt.taskCreated", { title: taskResponse.result.task_title }, language),
          "ok",
        );
        await refreshTasks();
      } else {
        setStatus(receiptStatus, describeError(taskResponse.error, language), "error");
      }
      renderReceipt();
    } else {
      setStatus(draftStatus, t("capture.sent", undefined, language), "ok");
    }
  } catch (error) {
    setStatus(draftStatus, redactSecrets(errorMessage(error)), "error");
  } finally {
    setBusy(false);
    renderAll();
  }
}

function resetDiscardArm(): void {
  if (state.discardTimer !== undefined) {
    window.clearTimeout(state.discardTimer);
    state.discardTimer = undefined;
  }
  state.discardArmed = false;
  discardButton.classList.remove("is-armed");
  discardButton.textContent = t("draft.discard", undefined, state.language);
}

async function handleDiscard(): Promise<void> {
  const draft = activeDraft(state.store);
  if (!draft || state.busy) return;
  if (!state.discardArmed) {
    state.discardArmed = true;
    discardButton.classList.add("is-armed");
    discardButton.textContent = t("draft.confirmDiscard", undefined, state.language);
    state.discardTimer = window.setTimeout(resetDiscardArm, 4000);
    return;
  }
  resetDiscardArm();
  setBusy(true);
  try {
    const response = await send<{ store: DraftStore }>({
      type: MSG.draftDelete,
      draftId: draft.draft_id,
    });
    if (!response.ok) {
      setStatus(draftStatus, describeError(response.error, state.language), "error");
      return;
    }
    await reloadState();
    state.listSignature = "";
    renderAll();
    setStatus(captureStatus, t("draft.discardStatus", undefined, state.language), "ok");
  } catch (error) {
    setStatus(draftStatus, errorMessage(error), "error");
  } finally {
    setBusy(false);
  }
}

function resetClearArm(): void {
  if (state.clearTimer !== undefined) {
    window.clearTimeout(state.clearTimer);
    state.clearTimer = undefined;
  }
  state.clearArmed = false;
  clearDraftsButton.classList.remove("is-armed");
  clearDraftsButton.textContent = t("settings.clearDrafts", undefined, state.language);
}

async function handleClearDrafts(): Promise<void> {
  if (state.busy || state.store.drafts.length === 0) return;
  if (!state.clearArmed) {
    state.clearArmed = true;
    clearDraftsButton.classList.add("is-armed");
    clearDraftsButton.textContent = t("settings.confirmClearDrafts", undefined, state.language);
    state.clearTimer = window.setTimeout(resetClearArm, 4000);
    return;
  }
  resetClearArm();
  setBusy(true);
  try {
    const response = await send<{ store: DraftStore }>({ type: MSG.draftClearAll });
    if (!response.ok) {
      setStatus(settingsStatus, describeError(response.error, state.language), "error");
      return;
    }
    await reloadState();
    state.listSignature = "";
    renderAll();
    setStatus(settingsStatus, t("settings.draftsCleared", undefined, state.language), "ok");
  } finally {
    setBusy(false);
  }
}

// ------------------------------------------------------------------ receipts + task intake

async function handleReceiptCreateTask(): Promise<void> {
  if (state.busy) return;
  const latest = state.receipts.receipts[0];
  if (!latest) return;
  const title = receiptTaskTitle.value.trim();
  if (!title) {
    setStatus(receiptStatus, t("destination.taskRequired", undefined, state.language), "warn");
    return;
  }
  setBusy(true);
  try {
    const response = await send<{ result: { task_id: string; task_title: string } }>({
      type: MSG.apiCreateTaskFromCapture,
      captureId: latest.capture_id,
      title,
    });
    if (!response.ok) {
      setStatus(receiptStatus, describeError(response.error, state.language), "error");
      return;
    }
    state.receipts = await loadReceiptStore();
    renderReceipt();
    setStatus(
      receiptStatus,
      t("receipt.taskCreated", { title: response.result.task_title }, state.language),
      "ok",
    );
    await refreshTasks();
  } finally {
    setBusy(false);
  }
}

async function handleReceiptAttachTask(): Promise<void> {
  if (state.busy) return;
  const latest = state.receipts.receipts[0];
  if (!latest) return;
  const taskId = taskSelect.value;
  if (!taskId) {
    setStatus(receiptStatus, t("receipt.selectTaskFirst", undefined, state.language), "warn");
    return;
  }
  const selectedTask = state.tasks.find((task) => task.id === taskId);
  setBusy(true);
  try {
    const response = await send<Record<string, unknown>>({
      type: MSG.apiAttachCapture,
      captureId: latest.capture_id,
      taskId,
      ...(selectedTask ? { taskTitle: selectedTask.title } : {}),
      ...(latest.page_title ? { summary: latest.page_title } : {}),
    });
    if (!response.ok) {
      setStatus(receiptStatus, describeError(response.error, state.language), "error");
      return;
    }
    state.receipts = await loadReceiptStore();
    renderReceipt();
    setStatus(receiptStatus, t("receipt.taskAttached", undefined, state.language), "ok");
    await refreshTasks();
  } finally {
    setBusy(false);
  }
}

// ------------------------------------------------------------------ offline export/import

function downloadTextFile(filename: string, contents: string, mime: string): void {
  const blob = new Blob([contents], { type: mime });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = filename;
  anchor.rel = "noopener";
  document.body.append(anchor);
  anchor.click();
  anchor.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

async function handleExportBundle(): Promise<void> {
  if (state.busy) return;
  const language = state.language;
  const response = await send<{ filename: string; json: string; count: number }>({
    type: MSG.draftExportBundle,
  });
  if (!response.ok) {
    setStatus(settingsStatus, describeError(response.error, language), "error");
    return;
  }
  if (response.count === 0) {
    setStatus(settingsStatus, t("settings.exportEmpty", undefined, language), "warn");
    return;
  }
  downloadTextFile(response.filename, response.json, "application/json");
  const key = response.count === 1 ? "settings.exported" : "settings.exportedMany";
  setStatus(settingsStatus, t(key, { count: response.count }, language), "ok");
}

async function handleImportFile(): Promise<void> {
  const file = importFileInput.files?.[0];
  if (!file) return;
  const language = state.language;
  setBusy(true);
  try {
    const json = await file.text();
    const response = await send<{ store: DraftStore; imported_count: number }>({
      type: MSG.draftImportBundle,
      json,
    });
    if (!response.ok) {
      setStatus(
        settingsStatus,
        t("settings.importFailed", { message: describeError(response.error, language) }, language),
        "error",
      );
      return;
    }
    await reloadState();
    state.listSignature = "";
    renderAll();
    setStatus(
      settingsStatus,
      t("settings.imported", { count: response.imported_count }, language),
      "ok",
    );
  } catch (error) {
    setStatus(
      settingsStatus,
      t("settings.importFailed", { message: errorMessage(error) }, language),
      "error",
    );
  } finally {
    importFileInput.value = "";
    setBusy(false);
  }
}

// ------------------------------------------------------------------ wiring

function onStorageChanged(
  changes: Record<string, chrome.storage.StorageChange>,
  areaName: string,
): void {
  if (areaName !== "local") return;
  const relevant =
    CONFIG_STORAGE_KEY in changes ||
    DRAFTS_STORAGE_KEY in changes ||
    QUEUE_STORAGE_KEY in changes ||
    RECEIPTS_STORAGE_KEY in changes;
  if (!relevant) return;
  void reloadState().then(() => {
    state.listSignature = "";
    renderAll();
  });
}

function wire(): void {
  connectionForm.addEventListener("submit", (event) => {
    event.preventDefault();
    void handleConnect();
  });
  disconnectButton.addEventListener("click", () => {
    void handleDisconnect();
  });
  projectSelect.addEventListener("change", () => {
    void handleProjectChange();
  });
  taskSelect.addEventListener("change", () => {
    void handleTaskChange();
  });
  createTaskCheckbox.addEventListener("change", () => {
    createTaskFields.hidden = !createTaskCheckbox.checked;
    if (createTaskCheckbox.checked && !taskTitleInput.value.trim()) {
      taskTitleInput.value = suggestedTaskTitle(activeDraft(state.store), state.language);
    }
  });
  languageSelect.addEventListener("change", () => {
    state.language = setLanguage(languageSelect.value);
    applyTranslations();
    state.listSignature = "";
    renderAll();
  });
  themeSelect.addEventListener("change", () => {
    applyTheme(themeSelect.value);
  });
  captureButton.addEventListener("click", () => {
    void handleCapture();
  });
  reopenButton.addEventListener("click", () => {
    void handleReopen();
  });
  submitButton.addEventListener("click", () => {
    void handleSubmit();
  });
  discardButton.addEventListener("click", () => {
    void handleDiscard();
  });
  draftSummary.addEventListener("change", () => {
    const draft = activeDraft(state.store);
    if (!draft) return;
    void (async () => {
      setStatus(draftStatus, t("draft.savingSummary", undefined, state.language));
      const response = await send<{ draft: CaptureDraft }>({
        type: MSG.draftSetSummary,
        draftId: draft.draft_id,
        summary: draftSummary.value,
      });
      if (!response.ok) {
        setStatus(draftStatus, describeError(response.error, state.language), "error");
        return;
      }
      setStatus(draftStatus, t("draft.savedLocally", undefined, state.language), "ok");
    })();
  });
  receiptCreateTask.addEventListener("click", () => {
    void handleReceiptCreateTask();
  });
  receiptAttachTask.addEventListener("click", () => {
    void handleReceiptAttachTask();
  });
  exportBundleButton.addEventListener("click", () => {
    void handleExportBundle();
  });
  importFileInput.addEventListener("change", () => {
    void handleImportFile();
  });
  importLabel.addEventListener("keydown", (event) => {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      importFileInput.click();
    }
  });
  clearDraftsButton.addEventListener("click", () => {
    void handleClearDrafts();
  });
  retryQueueButton.addEventListener("click", () => {
    void processQueue(true, true);
  });
  chrome.storage.onChanged.addListener(onStorageChanged);
  chrome.tabs.onActivated.addListener(() => {
    void refreshTabContext();
  });
  chrome.tabs.onUpdated.addListener((_tabId, changeInfo) => {
    if (changeInfo.status === "complete" || typeof changeInfo.title === "string") {
      void refreshTabContext();
    }
  });
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden && state.config.connected && state.queue.items.length > 0) {
      void processQueue(false);
    }
  });
}

async function init(): Promise<void> {
  state.language = loadLanguage();
  let savedTheme: string | null = null;
  try {
    savedTheme = localStorage.getItem(THEME_STORAGE_KEY);
  } catch {
    savedTheme = null;
  }
  applyTheme(savedTheme);
  try {
    statusBarVersion.textContent = `v${chrome.runtime.getManifest().version}`;
  } catch {
    // manifest unavailable in a bare test harness
  }
  await reloadState();
  state.language = loadLanguage();
  applyTranslations();
  languageSelect.value = state.language;
  themeSelect.value = state.theme;
  serverInput.value = state.config.server_url;
  wire();
  renderAll();
  await refreshTabContext();
  if (state.config.connected) {
    await refreshTasks();
    if (state.queue.items.length > 0) void processQueue(false);
  }
}

void init().catch((error: unknown) => {
  setStatus(connectionStatus, errorMessage(error), "error");
});
