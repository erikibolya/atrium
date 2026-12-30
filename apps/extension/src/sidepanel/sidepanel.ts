import { bindDiscussion } from "./discussion.ts";
import { ReceiptHistory, receiptLabel, videoOverview } from "./receipt-history.ts";
import { bindRecordingPreview } from "./record-preview.ts";
import { bindFilmstrip } from "./record-filmstrip.ts";
import { renderQueueItems } from "./queue-view.ts";
import { reviewArchive } from "../lib/archive.ts";
/**
 * Atrium Capture side panel control deck: connection (server URL + scoped PAT), bounded
 * project/role/task destination selection, screenshot capture trigger, local draft list with
 * panel notes, redacted upload with offline queue/backoff, task intake from capture, offline
 * export/import and settings. Drafts live in chrome.storage.local; all server requests are routed
 * through the background service worker and the PAT is never rendered back into the UI.
 */
import {
  clampTimecode,
  formatTimecode,
  type Annotation,
  type CaptureDraft,
} from "@atrium/annotations";
import type { ConnectionTestResult, TaskSummary } from "../lib/api.ts";
import {
  ConfigError,
  CONFIG_STORAGE_KEY,
  configForDisplay,
  connectionReference,
  disconnectConfig,
  loadConfig,
  sameConnection,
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
import { MSG, type MessageResponse, type RuntimeMessage, type UploadProgress } from "../lib/messages.ts";
import { sheetKey, type ContactSheet } from "../lib/contact-sheet.ts";
import { mountContactSheet } from "./contact-sheet.ts";
import {
  QUEUE_STORAGE_KEY,
  RECEIPTS_STORAGE_KEY,
  MAX_BUNDLE_BYTES,
  MAX_RECEIPTS,
  buildOfflineBundle,
  matchesConnection,
  offlineBundleFilename,
  interruptedUpload,
  loadQueueStore,
  loadReceiptStore,
  receiptsForConnection,
  visibleDrafts,
  type QueueItem,
  type QueueStore,
  type ReceiptStore,
  type UploadReceipt,
} from "../lib/offline.ts";
import { redactSecrets } from "../lib/redaction.ts";
import {
  connectionStatusModel,
  connectErrorMessage,
  draftBadgeModel,
  draftCountLabel,
  draftMetaLabel,
  projectRoleLabel,
  projectSelectOptions,
  queueItemFor,
  queueSummaryModel,
  receiptSummaryLines,
  shapeBadge,
  shapeLabel,
  suggestedTaskTitle,
  taskSelectOptions,
  uploadStatusLabel,
} from "../lib/sidepanel-model.ts";
import {
  RECORDINGS_STORAGE_KEY,
  RECORDING_STATE_STORAGE_KEY,
  IndexedDbRecordingMediaStore,
  allRecordingItems,
  emptyRecordingStore,
  idleRecordingStatus,
  loadRecordingStatus,
  loadRecordingStore,
  type RecordingDraft,
  type RecordingDraftLike,
  type RecordingStatus,
  type RecordingStore,
} from "../lib/recording-drafts.ts";
import { acceptPairingConfig } from "./pairing/pairing.ts";
import { renderPairingScreen } from "./pairing/pairing-screen.ts";
import {
  annotationTimeLabel,
  recordingBadgeModel,
  recordingDetailTitle,
  recordingListLabel,
  recordingMetaLabel,
  recordingStatusModel,
  timelineRenderModel,
  tracePreviewLines,
} from "./record-model.ts";
import {
  createVideoMarkerAnnotation,
  createVideoRangeAnnotation,
  timelineWindow,
  resetTimelineView,
  stepFrameTime,
  timelineKeyStep,
  validateRangeInputs,
  zoomTimelineAt,
  panTimeline,
  type TimelineView,
} from "../overlay/timeline.ts";

const THEME_STORAGE_KEY = "atrium:theme";
const THEMES = ["atrium-dark", "atrium-light", "atrium-brand", "atrium-high-contrast"] as const;
type ThemeId = (typeof THEMES)[number];
let sidepanelPort: chrome.runtime.Port | undefined;
let uploadRead = 0;
const activeUploads = new Map<string, UploadProgress>();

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

const pairingSteps = byId<HTMLDivElement>("pairing-steps");
const pairingStatus = byId<HTMLParagraphElement>("pairing-status");
const serverInput = byId<HTMLInputElement>("server-url");
const patInput = byId<HTMLInputElement>("pat-token");
const connectionForm = byId<HTMLFormElement>("connection-form");
const connectionDetails = byId<HTMLDetailsElement>("connection-details");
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
const receiptSelect = byId<HTMLSelectElement>("receipt-history");
const receiptHistory = new ReceiptHistory();
let editableReceipt: UploadReceipt | undefined;
let historyOptions = "";
const receiptLine = byId<HTMLParagraphElement>("receipt-line");
const sheetRoot = byId<HTMLDivElement>("receipt-contact-sheet");
const receiptTaskTitle = byId<HTMLInputElement>("receipt-task-title");
const receiptCreateTask = byId<HTMLButtonElement>("receipt-create-task");
const receiptAttachTask = byId<HTMLButtonElement>("receipt-attach-task");
const receiptStatus = byId<HTMLParagraphElement>("receipt-status");

const languageSelect = byId<HTMLSelectElement>("language-select");
const themeSelect = byId<HTMLSelectElement>("theme-select");
const exportBundleButton = byId<HTMLButtonElement>("export-bundle");
const exportReviewButton = byId<HTMLButtonElement>("export-review");
const storageWarning = byId<HTMLParagraphElement>("storage-warning");
const importFileInput = byId<HTMLInputElement>("import-file");
const importLabel = byId<HTMLLabelElement>("import-label");
const clearDraftsButton = byId<HTMLButtonElement>("clear-drafts");
const queueSummary = byId<HTMLParagraphElement>("queue-summary");
const queueItems = byId<HTMLDivElement>("queue-items");
const otherQueue = byId<HTMLParagraphElement>("queue-other");
const retryQueueButton = byId<HTMLButtonElement>("retry-queue");
const settingsStatus = byId<HTMLParagraphElement>("settings-status");

const statusBarText = byId<HTMLSpanElement>("status-bar-text");
const statusBarVersion = byId<HTMLSpanElement>("status-bar-version");

// P5-04 recording/trace UI
const recordStateBadge = byId<HTMLSpanElement>("record-state-badge");
const recordIndicator = byId<HTMLDivElement>("record-indicator");
const recordIndicatorText = byId<HTMLSpanElement>("record-indicator-text");
const recordTraceConsent = byId<HTMLInputElement>("record-trace-consent");
const recordStartButton = byId<HTMLButtonElement>("record-start");
const recordConfirmation = byId<HTMLElement>("record-confirmation");
const recordConfirmButton = byId<HTMLButtonElement>("record-confirm");
const recordBackButton = byId<HTMLButtonElement>("record-back");
const recordStopButton = byId<HTMLButtonElement>("record-stop");
const recordCancelButton = byId<HTMLButtonElement>("record-cancel");
const traceStartButton = byId<HTMLButtonElement>("trace-start");
const recordDebuggerBanner = byId<HTMLParagraphElement>("record-debugger-banner");
const recordStatus = byId<HTMLParagraphElement>("record-status");
const recordListEmpty = byId<HTMLParagraphElement>("record-list-empty");
const recordDraftList = byId<HTMLDivElement>("record-draft-list");
const recordDetail = byId<HTMLDivElement>("record-detail");
const recordDetailTitle = byId<HTMLHeadingElement>("record-detail-title");
const recordDetailBadge = byId<HTMLSpanElement>("record-detail-badge");
const recordDetailMeta = byId<HTMLParagraphElement>("record-detail-meta");
const recordTraceSummary = byId<HTMLParagraphElement>("record-trace-summary");
const recordVideo = byId<HTMLVideoElement>("record-video");
const mediaStatus = byId<HTMLParagraphElement>("record-media-status");
const recordTimeline = byId<HTMLDivElement>("record-timeline");
const timelinePlay = byId<HTMLButtonElement>("timeline-play");
const timelinePrevFrame = byId<HTMLButtonElement>("timeline-prev-frame");
const timelineNextFrame = byId<HTMLButtonElement>("timeline-next-frame");
const timelineTimecode = byId<HTMLSpanElement>("timeline-timecode");
const timelineZoomIn = byId<HTMLButtonElement>("timeline-zoom-in");
const timelineZoomOut = byId<HTMLButtonElement>("timeline-zoom-out");
const timelineZoomReset = byId<HTMLButtonElement>("timeline-zoom-reset");
const timelineScrub = byId<HTMLInputElement>("timeline-scrub");
const timelineTrack = byId<HTMLDivElement>("timeline-track");
const timelineRangeStart = byId<HTMLInputElement>("timeline-range-start");
const timelineRangeEnd = byId<HTMLInputElement>("timeline-range-end");
const timelineAddMarker = byId<HTMLButtonElement>("timeline-add-marker");
const timelineAddRange = byId<HTMLButtonElement>("timeline-add-range");
const timelineUndo = byId<HTMLButtonElement>("timeline-undo");
const timelineRedo = byId<HTMLButtonElement>("timeline-redo");
const timelineStatus = byId<HTMLParagraphElement>("timeline-status");
const recordTracePreview = byId<HTMLDivElement>("record-trace-preview");
const recordTraceLines = byId<HTMLParagraphElement>("record-trace-lines");
const tracePrev = byId<HTMLButtonElement>("record-trace-prev");
const traceNext = byId<HTMLButtonElement>("record-trace-next");
const tracePage = byId("record-trace-page");
const tracePaging = byId("record-trace-paging");
const tracePageSize = 8;
let traceOffset = 0;
const recordContactSheet = byId<HTMLDivElement>("record-contact-sheet");
const recordAnnotationList = byId<HTMLDivElement>("record-annotation-list");
const recordAnnotationEmpty = byId<HTMLParagraphElement>("record-annotation-empty");
const recordSummary = byId<HTMLTextAreaElement>("record-summary");
const recordSubmitButton = byId<HTMLButtonElement>("record-submit");
const recordDiscardButton = byId<HTMLButtonElement>("record-discard");
const recordDetailStatus = byId<HTMLParagraphElement>("record-detail-status");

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
  hasHidden: boolean;
  selectedTaskId: string | null;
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
  recordingStatus: RecordingStatus;
  recordingStore: RecordingStore;
  recordDiscardArmed: boolean;
  recordDiscardTimer: number | undefined;
  recordListSignature: string;
  timeline: TimelineUiState;
}

interface TimelineUiState {
  draftId: string | null;
  currentMs: number;
  view: TimelineView;
  undoStack: Annotation[][];
  redoStack: Annotation[][];
  selectedAnnotationId: string | null;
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
  hasHidden: false,
  selectedTaskId: null,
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
  recordingStatus: idleRecordingStatus(),
  recordingStore: emptyRecordingStore(),
  recordDiscardArmed: false,
  recordDiscardTimer: undefined,
  recordListSignature: "",
  timeline: {
    draftId: null,
    currentMs: 0,
    view: resetTimelineView(),
    undoStack: [],
    redoStack: [],
    selectedAnnotationId: null,
  },
};

async function send<T extends object>(message: RuntimeMessage): Promise<MessageResponse<T>> {
  try {
    const config = state.config;
    const result = await chrome.runtime.sendMessage({
      ...message, expected: connectionReference(config),
    }) as MessageResponse<T>;
    // Verification itself changes connected_at, project and profile.
    if (message.type !== MSG.apiTestConnection && !sameConnection(config, state.config)) {
      return { ok: false, error: { code: "connection_changed", message: "" } };
    }
    return result;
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
  if (connectionDetails.dataset.connected !== String(state.config.connected)) {
    connectionDetails.open = !state.config.connected && !activeRecordingItem() && !activeDraft(state.store);
    connectionDetails.dataset.connected = String(state.config.connected);
  }
  byId("destination-card").hidden = !state.config.connected;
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
  renderPairingScreen(
    { steps: pairingSteps, status: pairingStatus },
    state.config,
    state.language,
  );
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
  const tasks = state.tasksProjectId === state.config.project_id ? state.tasks : [];
  const selectedTaskId = state.selectedTaskId && tasks.some(task => task.id === state.selectedTaskId)
    ? state.selectedTaskId : null;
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
  textarea.value = edits.dirty.get(`${draftId}:${annotation.id}`) ?? annotation.note ?? "";
  textarea.setAttribute("aria-label", t("draft.noteAria", { shape: shapeLabel(annotation, language) }, language));
  textarea.addEventListener("change", () => {
    queueTextEdit(draftId, annotation.id, textarea.value, false);
  });

  row.append(head, textarea);
  return row;
}

// Scope the local edit chain to the pairing that received the input. A new
// pairing must neither run queued edits nor wait for a previous account.
function newEditScope() {
  return { tail: Promise.resolve(), dirty: new Map<string, string>() };
}
let edits = newEditScope();

function hasUnsaved(id: string): boolean {
  return [...edits.dirty.keys()].some(key => key.startsWith(`${id}:`));
}

function queueTextEdit(id: string, annotationId: string | null, value: string, recording: boolean): void {
  const scope = edits;
  const key = `${id}:${annotationId ?? "summary"}`;
  scope.dirty.set(key, value);
  const status = recording ? recordDetailStatus : draftStatus;
  const active = () => scope === edits && (recording ? activeRecordingItem() : activeDraft(state.store))?.draft_id === id;
  setStatus(status, t(annotationId ? "draft.savingNote" : "draft.savingSummary", undefined, state.language));
  scope.tail = scope.tail.then(async () => {
    if (scope !== edits || scope.dirty.get(key) !== value) return;
    const response = await send(recording
      ? annotationId
        ? { type: MSG.recordingUpdateNote, recordingId: id, annotationId, note: value }
        : { type: MSG.recordingSetSummary, recordingId: id, summary: value }
      : annotationId
        ? { type: MSG.draftUpdateNote, draftId: id, annotationId, note: value }
        : { type: MSG.draftSetSummary, draftId: id, summary: value });
    if (scope !== edits || scope.dirty.get(key) !== value) return;
    if (!response.ok) {
      if (active()) setStatus(status, redactSecrets(describeError(response.error, state.language), [state.config.token]), "error");
      return;
    }
    await reloadState();
    if (scope !== edits || scope.dirty.get(key) !== value) return;
    scope.dirty.delete(key);
    if (!active()) return;
    if (recording) renderRecording();
    else renderDraft();
    if (!hasUnsaved(id)) setStatus(status, t(annotationId ? "draft.noteSaved" : "draft.savedLocally", undefined, state.language), "ok");
  }).catch(() => {
    if (active()) setStatus(status, t("error.unknown", undefined, state.language), "error");
  });
}

function transferBadge(id: string, item: QueueItem | null, badge: { label: string; className: string }) {
  const active = activeUploads.has(id);
  if (!active && item?.hold !== "cancelled" && !interruptedUpload(item)) {
    return badge;
  }
  return { label: t(active ? "upload.uploading" : "upload.paused", undefined, state.language), className: "pill pill--warn" };
}

function renderDraftList(): void {
  const active = activeDraft(state.store);
  const fragment = document.createDocumentFragment();
  for (const draft of state.store.drafts) {
    const queueItem = queueItemFor(state.queue, draft.draft_id);
    const button = document.createElement("button");
    button.type = "button";
    button.className = "draft-list__item";
    button.setAttribute("role", "listitem");
    const isActive = active?.draft_id === draft.draft_id;
    button.classList.toggle("is-active", isActive);
    button.setAttribute("aria-pressed", isActive ? "true" : "false");
    button.dataset.draftId = draft.draft_id;
    const badge = transferBadge(draft.draft_id, queueItem, draftBadgeModel(draft, queueItem, state.language));
    button.textContent =
      t("draft.listItem", { title: draft.page_title || t("draft.untitled", undefined, state.language), badge: badge.label }, state.language) +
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
  storageWarning.hidden = !state.store.unavailable_count;
  storageWarning.textContent = state.store.unavailable_count
    ? t("settings.storagePartial", { count: state.store.unavailable_count }, language) : "";
  renderDraftList();
  const draft = activeDraft(state.store);
  if (draftCard.dataset.draftId !== (draft?.draft_id ?? "")) {
    draftCard.dataset.draftId = draft?.draft_id ?? "";
    draftSummary.value = draft?.summary ?? "";
    draftContext.textContent = draftContext.title = draftQueueNote.textContent = draftStatus.textContent = "";
    resetDiscardArm();
  }
  if (!draft) {
    draftCard.hidden = true;
    annotationList.replaceChildren();
    state.listSignature = "";
    statusBarText.textContent = t("footer.noDrafts", undefined, language);
    updateControls();
    return;
  }
  draftCard.hidden = false;
  const queueItem = queueItemFor(state.queue, draft.draft_id);
  const badge = transferBadge(draft.draft_id, queueItem, draftBadgeModel(draft, queueItem, language));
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
  if (queueItem && !activeUploads.has(draft.draft_id) && queueItem.hold !== "cancelled" &&
      !interruptedUpload(queueItem)) {
    draftQueueNote.hidden = false;
    draftQueueNote.textContent = queueItem.hold ? t(`settings.hold.${queueItem.hold}`, undefined, language) :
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
      if (textarea && document.activeElement !== textarea) {
        textarea.value = edits.dirty.get(`${draft.draft_id}:${annotation.id}`) ?? annotation.note ?? "";
      }
    });
  }
  annotationEmpty.hidden = draft.annotations.length > 0;
  if (document.activeElement !== draftSummary) {
    draftSummary.value = edits.dirty.get(`${draft.draft_id}:summary`) ?? draft.summary;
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

const discussion = bindDiscussion(send);
let mountedSheet: { key: string; language: Language; dispose: () => void } | undefined;

function clearSheet(): void {
  mountedSheet?.dispose();
  mountedSheet = undefined;
  sheetRoot.hidden = true;
}

function renderSheet(selected?: UploadReceipt): void {
  const key = sheetKey(state.config, selected);
  const language = state.language;
  if (key && mountedSheet?.key === key && mountedSheet.language === language) return;
  clearSheet();
  if (!key) return;
  sheetRoot.hidden = false;
  const dispose = mountContactSheet(sheetRoot, async () => {
    const response = await send<{ sheet: ContactSheet }>({
      type: MSG.contactSheet, receiptKey: key,
    });
    return response.ok ? response.sheet : { state: "unavailable" };
  }, {
    show: t("receipt.showSheet", undefined, language),
    hide: t("receipt.hideSheet", undefined, language),
    loading: t("receipt.loadingSheet", undefined, language),
    unavailable: t("receipt.sheetUnavailable", undefined, language),
    alt: t("receipt.sheetAlt", undefined, language),
  });
  mountedSheet = { key, language, dispose };
}

function renderReceipt(choice?: string): void {
  const { config, language } = state;
  const items = state.receipts.receipts;
  const { item, index, changed } = receiptHistory.resolve(items, choice);
  if (changed) {
    clearSheet();
    discussion.render(undefined, null, language);
    receiptTaskTitle.value = "";
    setStatus(receiptStatus, "");
    delete receiptCard.dataset.captureId;
  }
  const unique = item?.capture_id && !items.some(other => other !== item &&
    other.capture_id.toLowerCase() === item.capture_id.toLowerCase()) ? item : undefined;
  editableReceipt = index === 0 ? unique : undefined;
  renderSheet(unique);
  discussion.render(editableReceipt, config.profile?.account_id ?? null, language);
  byId("receipt-title-field").hidden = byId("receipt-actions").hidden = !editableReceipt;
  byId("receipt-read-only").hidden = !item || Boolean(editableReceipt);
  receiptCard.hidden = !item;
  byId("receipt-count").textContent = t("receipt.history", { count: items.length }, language);
  byId("receipt-capacity").textContent = t("receipt.capacity", { limit: MAX_RECEIPTS }, language);
  const labels = items.map(entry => receiptLabel(entry, language, config.token));
  const signature = JSON.stringify([language, labels]);
  if (signature !== historyOptions) {
    historyOptions = signature;
    receiptSelect.replaceChildren(...labels.map((label, position) => {
      const option = document.createElement("option");
      option.value = String(position);
      option.textContent = `${position ? position + 1 : t("receipt.latest", undefined, language)} · ${label}`;
      return option;
    }));
  }
  receiptSelect.value = item ? String(index) : "";
  const video = byId("receipt-video");
  video.textContent = item ? videoOverview(item) : "";
  video.hidden = !video.textContent;
  if (!item) {
    receiptLine.textContent = "";
    return;
  }
  const task = item.task_title || state.tasks.find(task => task.id === item.task_id)?.title || item.task_id;
  const link = task ? t("receipt.link", { title: task }, language) : t("receipt.noLink", undefined, language);
  const lines = receiptSummaryLines(item, language);
  // Keep the existing latest-upload references; history needs no internal IDs.
  const details = editableReceipt ? [lines.capture, lines.round] : [];
  receiptLine.textContent = redactSecrets([labels[index], link, ...details].filter(Boolean).join(" · "), [config.token]);
  if (editableReceipt) {
    receiptCard.dataset.captureId = redactSecrets(item.capture_id, [config.token]);
    if (changed || (document.activeElement !== receiptTaskTitle && !receiptTaskTitle.value.trim())) {
      receiptTaskTitle.value = redactSecrets(item.page_title, [config.token]) || t("receipt.taskTitlePlaceholder", undefined, language);
    }
  } else {
    receiptTaskTitle.value = "";
    delete receiptCard.dataset.captureId;
  }
}

async function refreshUploads(): Promise<void> {
  const generation = ++uploadRead;
  if (!state.config.connected) return;
  connectPanel();
  const scope = edits;
  const response = await send<{ uploads: UploadProgress[] }>({ type: MSG.apiProcessQueue, inspect: true });
  if (generation !== uploadRead || scope !== edits) return;
  activeUploads.clear();
  if (response?.ok) {
    for (const progress of response.uploads ?? []) activeUploads.set(progress.draftId, progress);
  }
  renderAll();
}

function connectPanel(): void {
  if (sidepanelPort || !chrome.runtime.connect) return;
  const port = chrome.runtime.connect({ name: "atrium-sidepanel" });
  sidepanelPort = port;
  port.onMessage?.addListener(message => {
    if (message?.type === MSG.uploadsChanged && sidepanelPort === port) void refreshUploads();
  });
  port.onDisconnect?.addListener(() => {
    if (sidepanelPort !== port) return;
    sidepanelPort = undefined;
    uploadRead++;
    activeUploads.clear();
    renderAll();
  });
}

async function stopTransfer(progress: UploadProgress): Promise<void> {
  if (activeUploads.get(progress.draftId)?.attemptId !== progress.attemptId) return;
  const scope = edits;
  const reply = await send({ type: MSG.cancelUpload, draftId: progress.draftId, attemptId: progress.attemptId });
  if (scope !== edits) return;
  if (!reply.ok) setStatus(settingsStatus, describeError(reply.error, state.language), "error");
  await refreshUploads();
}

async function retryTransfer(item: QueueItem): Promise<void> {
  if (state.busy || !matchesConnection(item, state.config) || activeUploads.has(item.draft_id)) return;
  const scope = edits;
  const status = activeRecordingItem()?.draft_id === item.draft_id ? recordDetailStatus
    : activeDraft(state.store)?.draft_id === item.draft_id ? draftStatus : settingsStatus;
  setBusy(true);
  status.textContent = "";
  try {
    await scope.tail;
    if (scope !== edits) return;
    if (hasUnsaved(item.draft_id)) {
      setStatus(status, t("error.uploadReview", undefined, state.language), "warn");
      return;
    }
    connectPanel();
    const reply = await send({ type: MSG.apiProcessQueue, retryId: item.draft_id,
      key: item.idempotency_key, attemptId: item.attempt_id });
    await reloadState();
    if (scope !== edits) return;
    if (reply.ok) setStatus(settingsStatus, t("settings.queueSent", { count: 1 }, state.language), "ok");
    else if (reply.error.code !== "upload_cancelled") setStatus(status, describeError(reply.error, state.language), "error");
  } finally {
    setBusy(false);
    renderAll();
  }
}

function uploadControls(prefix: "draft" | "record", current: () => string | undefined) {
  const status = byId(`${prefix}-upload-status`);
  const cancel = byId<HTMLButtonElement>(`${prefix}-upload-cancel`);
  const retry = byId<HTMLButtonElement>(`${prefix}-upload-retry`);
  cancel.addEventListener("click", () => {
    const progress = activeUploads.get(current() ?? "");
    if (progress) void stopTransfer(progress);
  });
  retry.addEventListener("click", () => {
    const item = queueItemFor(state.queue, current() ?? "");
    if (item) void retryTransfer(item);
  });
  return () => {
    const id = current() ?? "";
    const progress = activeUploads.get(id);
    const item = queueItemFor(state.queue, id);
    cancel.hidden = !progress;
    retry.hidden = Boolean(progress || !item || (item.hold && item.hold !== "cancelled"));
    retry.disabled = state.busy;
    if (progress) status.dataset.phase = progress.phase;
    else delete status.dataset.phase;
    let text = "";
    if (progress) text = t(`upload.${progress.phase}`, undefined, state.language);
    else if (item?.hold && (prefix === "record" || item.hold === "cancelled")) {
      text = t(`settings.hold.${item.hold}`, undefined, state.language);
    } else if (interruptedUpload(item)) text = t("upload.interrupted", undefined, state.language);
    if (status.textContent !== text) status.textContent = text;
  };
}

const renderRecordUpload = uploadControls("record", () => activeRecordingItem()?.draft_id);
const renderDraftUpload = uploadControls("draft", () => activeDraft(state.store)?.draft_id);

function renderQueue(): void {
  const model = queueSummaryModel(state.queue, Date.now(), state.language);
  queueSummary.textContent = model.text;
  retryQueueButton.disabled = state.busy || !state.config.connected || !model.retryEnabled;
  otherQueue.hidden = !state.hasHidden;
  const all = [...state.store.drafts, ...allRecordingItems(state.recordingStore)];
  renderQueueItems(queueItems, state.queue.items, new Map(all.map(item => [item.draft_id, item.page_title])),
    state.language, state.busy, item => void cancelUpload(item), renderAll,
    { active: activeUploads, stop: stopTransfer, retry: retryTransfer });
}

async function cancelUpload(item: QueueItem): Promise<void> {
  if (state.busy || !matchesConnection(item, state.config)) return;
  setBusy(true);
  try {
    const response = await send({ type: MSG.cancelUpload, draftId: item.draft_id, key: item.idempotency_key,
      removeAttempt: item.attempt_id });
    await reloadState();
    renderAll();
    setStatus(settingsStatus, response.ok ? t("settings.queueRemoved", undefined, state.language)
      : describeError(response.error, state.language), response.ok ? "ok" : "error");
  } finally {
    setBusy(false);
  }
}

function canSubmit(id: string): boolean {
  const item = queueItemFor(state.queue, id);
  return Boolean(state.config.connected && state.config.profile?.account_id && state.config.project_id &&
    !activeUploads.has(id) && (!item?.hold || item.hold === "edited"));
}

function hasLocalData(): boolean {
  return Boolean(state.store.drafts.length || state.store.unavailable_count || state.queue.items.length ||
    state.recordingStore.recordings.length || state.recordingStore.traces.length);
}

function updateControls(): void {
  renderRecordUpload();
  renderDraftUpload();
  const draft = activeDraft(state.store);
  connectButton.disabled = state.busy;
  disconnectButton.disabled = state.busy;
  const partial = Boolean(state.store.unavailable_count);
  captureButton.disabled = state.busy || partial || state.store.drafts.length >= MAX_LOCAL_DRAFTS;
  reopenButton.disabled = state.busy || !draft || partial;
  discardButton.disabled = state.busy || !draft || partial;
  draftSummary.disabled = partial;
  submitButton.disabled = state.busy || !draft || partial || !canSubmit(draft.draft_id);
  submitButton.title = state.config.connected ? "" : t("error.notConnected", undefined, state.language);
  createTaskCheckbox.disabled = state.busy;
  taskTitleInput.disabled = state.busy;
  exportReviewButton.disabled = exportBundleButton.disabled = state.busy || partial || !hasLocalData();
  importLabel.setAttribute("aria-disabled", state.busy || partial ? "true" : "false");
  importFileInput.disabled = state.busy || partial;
  clearDraftsButton.disabled = state.busy || state.hasHidden || !hasLocalData();
  receiptCreateTask.disabled = receiptAttachTask.disabled = state.busy || !editableReceipt;
  const statusModel = recordingStatusModel(state.recordingStatus, state.language);
  if (!statusModel.canStart) {
    recordingConsent = null;
    recordTraceConsent.checked = false;
  }
  renderConsent();
  recordConfirmation.hidden = !recordingConsent;
  recordStartButton.hidden = !statusModel.canStart || Boolean(recordingConsent);
  byId("record-options").hidden = statusModel.indicatorVisible || Boolean(recordingConsent);
  recordConfirmButton.disabled = recordBackButton.disabled = state.busy || !recordingConsent;
  recordStopButton.hidden = !statusModel.canStop;
  recordCancelButton.hidden = !statusModel.canCancel;
  recordStartButton.disabled = state.busy || recordStartButton.hidden;
  recordStopButton.disabled = state.busy || !statusModel.canStop;
  recordCancelButton.disabled = state.busy || !statusModel.canCancel;
  traceStartButton.disabled = state.busy || Boolean(recordingConsent) || !statusModel.canTraceStart;
  recordTraceConsent.disabled = state.busy || Boolean(recordingConsent) || !statusModel.canStart;
  const activeRecording = activeRecordingItem();
  recordSubmitButton.disabled = state.busy || !activeRecording || !canSubmit(activeRecording.draft_id) ||
    (activeRecording.kind === "video" && !preview.hasMedia);
  recordSubmitButton.title = state.config.connected ? "" : t("error.notConnected", undefined, state.language);
  recordDiscardButton.disabled = state.busy || !activeRecording;
  updateTimelineControls();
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
  renderRecording();
  updateControls();
}

function setBusy(value: boolean): void {
  state.busy = value;
  renderQueue();
  updateControls();
}

// ------------------------------------------------------------------ recording/trace UI

function activeRecordingItem(): RecordingDraftLike | null {
  const store = state.recordingStore;
  const id = store.active_id;
  if (!id) return allRecordingItems(store)[0] ?? null;
  return allRecordingItems(store).find((item) => item.draft_id === id) ?? null;
}

function activeVideoDraft(): RecordingDraft | null {
  const item = activeRecordingItem();
  return item && item.kind === "video" ? item : null;
}

function readAnnotationTokenColor(): string {
  try {
    const styles = getComputedStyle(document.documentElement);
    const value = styles.getPropertyValue("--atrium-annotation-red").trim();
    if (value) return value;
  } catch {
    // fall through
  }
  return "";
}

const filmstrip = bindFilmstrip({
  player: recordVideo,
  panel: recordContactSheet,
  toggle: byId<HTMLButtonElement>("record-frames-toggle"),
  status: byId("record-contact-sheet-text"),
  frames: byId("record-frames"),
}, seekTimeline);

const preview = bindRecordingPreview(recordVideo, () => {
  const draft = activeVideoDraft();
  if (!draft || draft.draft_id !== state.timeline.draftId) return;
  if (preview.ready()) state.timeline.currentMs = preview.position();
  renderPlayhead(draft);
  if (mediaStatus.dataset.state !== preview.state) {
    renderMediaStatus();
    updateControls();
  }
}, filmstrip.clear);

function renderMediaStatus(): void {
  const draft = activeVideoDraft();
  if (draft && preview.ready()) filmstrip.show(draft.media, state.language);
  const status = preview.state;
  mediaStatus.dataset.state = status;
  if (status === "ready" || status === "empty") {
    setStatus(mediaStatus, "");
    return;
  }
  setStatus(mediaStatus, t(`record.media.${status}`, undefined, state.language),
    status === "loading" ? undefined : status === "failed" ? "error" : "warn");
}

function seekTimeline(ms: number): void {
  const draft = activeVideoDraft();
  if (!draft) return;
  if (preview.ready()) preview.seek(ms);
  else {
    // Metadata-only bundles can still be annotated at an explicit time.
    state.timeline.currentMs = clampTimecode(ms, draft.media.duration_ms);
    renderPlayhead(draft);
  }
}

function ensureTimelineFor(draft: RecordingDraft): void {
  if (state.timeline.draftId === draft.draft_id) {
    state.timeline.currentMs = clampTimecode(state.timeline.currentMs, draft.media.duration_ms);
    return;
  }
  state.timeline.draftId = draft.draft_id;
  state.timeline.currentMs = 0;
  state.timeline.view = resetTimelineView();
  state.timeline.undoStack = [];
  state.timeline.redoStack = [];
  state.timeline.selectedAnnotationId = null;
  timelineStatus.textContent = "";
  timelineRangeStart.value = "0";
  timelineRangeEnd.value = String(Math.min(1000, draft.media.duration_ms));
}

function jumpToAnnotation(annotation: Annotation): void {
  if (!annotation.time) return;
  state.timeline.selectedAnnotationId = annotation.id;
  seekTimeline("at_ms" in annotation.time ? annotation.time.at_ms : annotation.time.start_ms);
  setStatus(timelineStatus, annotationTimeLabel(annotation, state.language));
  for (const button of timelineTrack.querySelectorAll<HTMLElement>(".timeline-marker")) {
    button.classList.toggle("is-selected", button.dataset.annotationId === annotation.id);
  }
}

function renderMarkers(draft: RecordingDraft): void {
  const focused = document.activeElement as HTMLElement | null;
  const { markers } = timelineRenderModel(draft, state.timeline.view);
  const markerNodes = document.createDocumentFragment();
  for (const marker of markers) {
    const button = document.createElement("button");
    button.type = "button";
    button.className = `${marker.className}${marker.annotation.id === state.timeline.selectedAnnotationId ? " is-selected" : ""}`;
    button.dataset.annotationId = marker.annotation.id;
    button.style.setProperty("left", `${marker.leftPercent}%`);
    button.style.setProperty(
      "width",
      marker.annotation.time && "at_ms" in marker.annotation.time ? "12px" : `${Math.max(0.5, marker.widthPercent)}%`,
    );
    button.textContent = marker.label;
    button.title = marker.title;
    button.setAttribute("aria-label", `${annotationTimeLabel(marker.annotation, state.language)} ${shapeLabel(marker.annotation, state.language)}`);
    button.addEventListener("click", () => jumpToAnnotation(marker.annotation));
    markerNodes.append(button);
  }
  timelineTrack.replaceChildren(markerNodes);
  if (focused?.classList.contains("timeline-marker")) {
    Array.from(timelineTrack.querySelectorAll<HTMLElement>(".timeline-marker"))
      .find(button => button.dataset.annotationId === focused.dataset.annotationId)?.focus();
  }
}

function renderPlayhead(draft: RecordingDraft): void {
  const duration = draft.media.duration_ms;
  const current = state.timeline.currentMs;
  let visible = timelineWindow(duration, state.timeline.view);
  if (current < visible.startMs || current > visible.endMs) {
    state.timeline.view = panTimeline(state.timeline.view, current - visible.startMs - visible.spanMs / 2, duration);
    visible = timelineWindow(duration, state.timeline.view);
    renderMarkers(draft);
  }
  timelineScrub.min = String(visible.startMs);
  timelineScrub.max = String(visible.endMs);
  timelineScrub.value = String(current);
  timelineScrub.setAttribute("aria-valuetext", formatTimecode(current));
  timelineTimecode.textContent = formatTimecode(current);
  timelinePlay.textContent = t(preview.playing() ? "record.pause" : "record.play", undefined, state.language);
}

function updateTimelineControls(): void {
  timelineUndo.disabled = state.busy || state.timeline.undoStack.length === 0;
  timelineRedo.disabled = state.busy || state.timeline.redoStack.length === 0;
  timelinePlay.disabled = !preview.ready();
  timelinePrevFrame.disabled = !preview.ready();
  timelineNextFrame.disabled = !preview.ready();
  timelineAddMarker.disabled = state.busy || preview.state === "loading";
  timelineAddRange.disabled = state.busy;
  timelineScrub.disabled = state.busy || preview.state === "loading";
}

function renderTimeline(draft: RecordingDraft): void {
  timelineZoomReset.textContent = `${Number(state.timeline.view.zoom.toFixed(2)).toLocaleString(state.language)}×`;
  renderMarkers(draft);
  renderPlayhead(draft);
  updateTimelineControls();
}

async function handleRecordingSelect(recordingId: string): Promise<void> {
  if (state.busy) return;
  const response = await send<{ store: RecordingStore }>({
    type: MSG.recordingSetActive,
    recordingId,
  });
  if (!response.ok) {
    setStatus(recordStatus, describeError(response.error, state.language), "error");
    return;
  }
  await reloadState();
  state.recordListSignature = "";
  resetRecordDiscardArm();
  renderRecording();
  updateControls();
}

function buildRecordingAnnotationRow(draft: RecordingDraftLike, annotation: Annotation): HTMLElement {
  const language = state.language;
  const row = document.createElement("div");
  row.className = "annotation-row";
  row.dataset.annotationId = annotation.id;

  const head = document.createElement("div");
  head.className = "annotation-row__head record-annotation-head";

  const badge = document.createElement("span");
  badge.className = "annotation-badge";
  badge.textContent = shapeBadge(annotation);

  const kind = document.createElement("span");
  kind.className = "annotation-kind";
  kind.textContent = shapeLabel(annotation, language);

  const time = document.createElement("button");
  time.type = "button";
  time.hidden = !annotation.time;
  time.className = "button button--compact record-annotation-time";
  time.textContent = annotationTimeLabel(annotation, language);
  time.addEventListener("click", () => jumpToAnnotation(annotation));

  const swatch = document.createElement("span");
  swatch.className = "annotation-swatch";
  swatch.style.setProperty("--annotation-color", annotation.style.color);
  swatch.title = annotation.style.color;

  const remove = document.createElement("button");
  remove.type = "button";
  remove.className = "button button--danger button--compact record-annotation-delete";
  remove.textContent = t("overlay.delete", undefined, language);
  remove.setAttribute("aria-label", t("record.deleteAnnotation", undefined, language));
  remove.addEventListener("click", () => {
    queueRecordingEdit(draft.draft_id, () => {
      const current = activeVideoDraft();
      if (current) return applyRecordingAnnotations(current.annotations.filter(item => item.id !== annotation.id));
    });
  });

  head.append(badge, kind, time, swatch, remove);

  const textarea = document.createElement("textarea");
  textarea.className = "input textarea annotation-note";
  textarea.rows = 2;
  textarea.maxLength = 4000;
  textarea.placeholder = t("draft.notePlaceholder", undefined, language);
  textarea.value = edits.dirty.get(`${draft.draft_id}:${annotation.id}`) ?? annotation.note ?? "";
  textarea.setAttribute("aria-label", t("record.annotationNoteAria", { shape: shapeLabel(annotation, language) }, language));
  textarea.addEventListener("change", () => {
    queueTextEdit(draft.draft_id, annotation.id, textarea.value, true);
  });

  row.append(head, textarea);
  return row;
}

function renderTrace(active: RecordingDraftLike | null, move = 0): void {
  const trace = active?.trace;
  const total = trace ? trace.network.length + trace.console.length + trace.actions.length : 0;
  const last = Math.max(0, Math.ceil(total / tracePageSize) - 1);
  traceOffset = Math.min(last * tracePageSize, Math.max(0, traceOffset + move * tracePageSize));
  recordTracePreview.hidden = !trace;
  tracePaging.hidden = total <= tracePageSize;
  tracePrev.disabled = traceOffset === 0;
  traceNext.disabled = traceOffset + tracePageSize >= total;
  const entries = trace && active ? tracePreviewLines(active, tracePageSize, traceOffset) : [];
  tracePage.textContent = total ? t("record.tracePage", {
    start: traceOffset + 1, end: traceOffset + entries.length, total,
  }, state.language) : "";
  const contents = trace ? entries.join("\n") || t("record.traceEmpty", undefined, state.language) : "";
  if (contents !== recordTraceLines.textContent || move) {
    recordTraceLines.textContent = contents;
    recordTraceLines.scrollTop = 0;
  }
  if (move && (move < 0 ? tracePrev : traceNext).disabled) recordTraceLines.focus();
}

function renderRecording(): void {
  const language = state.language;
  const statusModel = recordingStatusModel(state.recordingStatus, language);
  recordStateBadge.textContent = statusModel.label;
  recordStateBadge.className = statusModel.className;
  recordIndicator.hidden = !statusModel.indicatorVisible;
  recordIndicatorText.textContent = statusModel.indicatorText;
  recordDebuggerBanner.hidden = !statusModel.debuggerBannerVisible;
  const statusParts = [statusModel.detail, ...statusModel.warnings].filter(Boolean);
  setStatus(
    recordStatus,
    statusParts.join(" · "),
    statusModel.state === "error"
      ? "error"
      : statusModel.warnings.length > 0
        ? "warn"
        : statusModel.state === "ready"
          ? "ok"
          : undefined,
  );

  const items = allRecordingItems(state.recordingStore);
  byId("record-library").hidden = items.length === 0;
  recordListEmpty.hidden = items.length > 0 || statusModel.indicatorVisible;
  const fragment = document.createDocumentFragment();
  const active = activeRecordingItem();
  for (const item of items) {
    const queueItem = queueItemFor(state.queue, item.draft_id);
    const badge = transferBadge(item.draft_id, queueItem, recordingBadgeModel(item, queueItem, language));
    const button = document.createElement("button");
    button.type = "button";
    button.className = "draft-list__item";
    const isActive = active?.draft_id === item.draft_id;
    button.classList.toggle("is-active", isActive);
    button.setAttribute("aria-pressed", isActive ? "true" : "false");
    button.dataset.recordingId = item.draft_id;
    button.textContent =
      recordingListLabel(item, badge.label, language) +
      (isActive ? ` · ${t("draft.selected", undefined, language)}` : "");
    button.addEventListener("click", () => {
      if (isActive && item.kind === "video" && ["missing", "failed"].includes(preview.state)) {
        preview.select(null);
        renderRecording();
        return;
      }
      void handleRecordingSelect(item.draft_id);
    });
    fragment.append(button);
  }
  recordDraftList.replaceChildren(fragment);

  if (recordDetail.dataset.draftId !== (active?.draft_id ?? "")) {
    traceOffset = 0;
    recordTraceLines.scrollTop = 0;
    recordDetail.dataset.draftId = active?.draft_id ?? "";
    recordSummary.value = active?.summary ?? "";
    setStatus(recordDetailStatus, "");
    resetRecordDiscardArm();
  }
  preview.select(active?.kind === "video" ? active : null);
  renderTrace(active);
  renderMediaStatus();
  if (active?.kind !== "video") {
    state.timeline.draftId = null;
    state.recordListSignature = "";
    recordAnnotationList.replaceChildren();
    timelineTrack.replaceChildren();
    recordTimeline.hidden = true;
    recordContactSheet.hidden = true;
  }
  if (!active) {
    recordDetail.hidden = true;
    recordDetailTitle.textContent = recordDetailMeta.textContent = "";
    recordTraceSummary.textContent = "";
    timelineStatus.textContent = "";
    updateControls();
    return;
  }
  recordDetail.hidden = false;
  recordDetailTitle.textContent = recordingDetailTitle(active, language);
  const activeQueue = queueItemFor(state.queue, active.draft_id);
  const activeBadge = transferBadge(active.draft_id, activeQueue, recordingBadgeModel(active, activeQueue, language));
  recordDetailBadge.textContent = activeBadge.label;
  recordDetailBadge.className = activeBadge.className;
  recordDetailMeta.textContent = recordingMetaLabel(active, language);
  if (active.kind === "video" && active.trace) {
    recordTraceSummary.hidden = false;
    recordTraceSummary.textContent = t(
      "record.metaTrace",
      {
        console: active.trace.console.length,
        network: active.trace.network.length,
        actions: active.trace.actions.length,
      },
      language,
    );
  } else {
    recordTraceSummary.hidden = true;
    recordTraceSummary.textContent = "";
  }

  if (active.kind === "video") {
    ensureTimelineFor(active);
    recordTimeline.hidden = false;
    const signature = JSON.stringify([active.draft_id, language, active.annotations.map(({ note, ...rest }) => rest)]);
    if (signature !== state.recordListSignature) {
      state.recordListSignature = signature;
      recordAnnotationList.replaceChildren(
        ...active.annotations.map((annotation) => buildRecordingAnnotationRow(active, annotation)),
      );
    } else {
      recordAnnotationList.querySelectorAll<HTMLTextAreaElement>("textarea").forEach((textarea, index) => {
        const annotation = active.annotations[index];
        if (document.activeElement !== textarea) textarea.value = edits.dirty.get(`${active.draft_id}:${annotation?.id}`) ?? annotation?.note ?? "";
      });
    }
    recordAnnotationEmpty.hidden = active.annotations.length > 0;
    renderTimeline(active);
  } else {
    recordAnnotationEmpty.hidden = true;
  }
  if (document.activeElement !== recordSummary) {
    recordSummary.value = edits.dirty.get(`${active.draft_id}:summary`) ?? active.summary;
  }
  updateControls();
}

function resetRecordDiscardArm(): void {
  if (state.recordDiscardTimer !== undefined) {
    window.clearTimeout(state.recordDiscardTimer);
    state.recordDiscardTimer = undefined;
  }
  state.recordDiscardArmed = false;
  recordDiscardButton.classList.remove("is-armed");
  recordDiscardButton.textContent = t("record.discard", undefined, state.language);
}

// A change on blur may immediately precede another edit or Submit. Serialize those
// actions so the next annotation snapshot includes the redacted, persisted note.
function queueRecordingEdit(id: string, edit: () => void | Promise<void>): void {
  const scope = edits;
  scope.tail = scope.tail.then(async () => {
    if (scope === edits && activeRecordingItem()?.draft_id === id) await edit();
  }).catch(() => {
    if (scope === edits && activeRecordingItem()?.draft_id === id) {
      scope.dirty.set(`${id}:annotations`, "");
      setStatus(recordDetailStatus, t("error.unknown", undefined, state.language), "error");
    }
  });
}

async function applyRecordingAnnotations(
  nextAnnotations: Annotation[],
  operation: "add" | "undo" | "redo" = "add",
): Promise<void> {
  const draft = activeVideoDraft();
  if (!draft) return;
  // Undo changes membership, keeping edits to annotations that still exist.
  const latest = new Map(draft.annotations.map(item => [item.id, item]));
  const scope = edits;
  const response = await send<{ draft: RecordingDraftLike }>({
    type: MSG.recordingSetAnnotations,
    recordingId: draft.draft_id,
    annotations: nextAnnotations.map(item => latest.get(item.id) ?? item),
  });
  if (scope !== edits || activeVideoDraft()?.draft_id !== draft.draft_id) return;
  if (!response.ok) {
    scope.dirty.set(`${draft.draft_id}:annotations`, "");
    setStatus(timelineStatus, describeError(response.error, state.language), "error");
    return;
  }
  scope.dirty.delete(`${draft.draft_id}:annotations`);
  const { undoStack, redoStack } = state.timeline;
  if (operation === "undo") undoStack.pop();
  if (operation === "redo") redoStack.pop();
  if (operation === "add") redoStack.length = 0;
  const stack = operation === "undo" ? redoStack : undoStack;
  stack.push(draft.annotations);
  if (stack.length > 50) stack.shift();
  await reloadState();
  if (scope !== edits) return;
  renderRecording();
  if (activeVideoDraft()?.draft_id !== draft.draft_id) return;
  setStatus(timelineStatus, t("record.timelineStatus", undefined, state.language), "ok");
}

function addMarkerAtPlayhead(position: number): Promise<void> | void {
  const draft = activeVideoDraft();
  if (!draft) return;
  const color = readAnnotationTokenColor();
  if (!color) {
    setStatus(timelineStatus, t("error.unknown", undefined, state.language), "error");
    return;
  }
  try {
    const marker = createVideoMarkerAnnotation(draft, position, draft.media.duration_ms, { color });
    return applyRecordingAnnotations([...draft.annotations, marker]);
  } catch (error) {
    setStatus(timelineStatus, redactSecrets(errorMessage(error)), "error");
  }
}

function addRangeFromInputs(): Promise<void> | void {
  const draft = activeVideoDraft();
  if (!draft) return;
  const startMs = Number(timelineRangeStart.value || NaN);
  const endMs = Number(timelineRangeEnd.value || NaN);
  const checked = validateRangeInputs(startMs, endMs, draft.media.duration_ms);
  if (!checked.ok) {
    const key = !Number.isInteger(startMs) || !Number.isInteger(endMs) ? "record.rangeInteger"
      : startMs < 0 || endMs > draft.media.duration_ms ? "record.rangeBounds" : "record.rangeOrder";
    setStatus(timelineStatus, t(key, undefined, state.language), "error");
    return;
  }
  const color = readAnnotationTokenColor();
  if (!color) return;
  try {
    const range = createVideoRangeAnnotation(draft, draft.media.duration_ms, {
      color,
      startMs: checked.start_ms,
      endMs: checked.end_ms,
    });
    return applyRecordingAnnotations([...draft.annotations, range]);
  } catch (error) {
    setStatus(timelineStatus, redactSecrets(errorMessage(error)), "error");
  }
}

function restoreRecordingAnnotations(operation: "undo" | "redo"): void {
  const draft = activeVideoDraft();
  if (!draft) return;
  queueRecordingEdit(draft.draft_id, () => {
    const snapshot = (operation === "undo" ? state.timeline.undoStack : state.timeline.redoStack).at(-1);
    if (snapshot) return applyRecordingAnnotations(snapshot, operation);
  });
}

interface RecordingConsent {
  target: { id: number; windowId: number; origin: string };
  video: boolean;
  attachTrace: boolean;
}

let recordingConsent: RecordingConsent | null = null;
let consentRevision = 0;

function renderConsent(): void {
  const target = byId("record-target");
  if (!recordingConsent) {
    target.textContent = "";
    return;
  }
  const { video, attachTrace, target: { origin } } = recordingConsent;
  const prompt = t(video ? "record.reviewVideo" : "record.reviewTrace", { origin }, state.language);
  const privacy = !video || attachTrace ? ` ${t("record.traceOnlyHint", undefined, state.language)}` : "";
  target.textContent = prompt + privacy;
  recordConfirmButton.textContent = t(video ? "record.confirmVideo" : "record.confirmTrace", undefined, state.language);
}

function resetConsent(restoreFocus = false): void {
  ++consentRevision;
  recordTraceConsent.checked = false;
  if (!recordingConsent) return;
  const previous = recordingConsent.video ? recordStartButton : traceStartButton;
  recordingConsent = null;
  updateControls();
  if (restoreFocus) previous.focus();
}

async function reviewRecording(video: boolean): Promise<void> {
  if (state.busy || recordingConsent) return;
  const revision = ++consentRevision;
  const attachTrace = video && recordTraceConsent.checked;
  recordTraceConsent.checked = false;
  const language = state.language;
  setBusy(true);
  try {
    const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
    if (revision !== consentRevision) return;
    if (!tab || typeof tab.id !== "number" || !/^https?:\/\//i.test(tab.url ?? "")) {
      setStatus(recordStatus, t("capture.unsupportedPage", undefined, language), "error");
      return;
    }
    const origin = new URL(tab.url!).origin;
    recordingConsent = { video, attachTrace, target: { id: tab.id, windowId: tab.windowId, origin } };
    setStatus(recordStatus, "");
  } catch {
    setStatus(recordStatus, t("capture.tabUnavailable", undefined, language), "error");
  } finally {
    setBusy(false);
    // Holding Enter when opening the review cannot also start recording.
    if (recordingConsent) recordBackButton.focus();
  }
}

async function requestRecordingPermissionsFromGesture(): Promise<boolean> {
  try {
    const permissions = (
      globalThis as unknown as {
        chrome?: {
          permissions?: {
            request?(query: { permissions: string[] }): Promise<boolean>;
          };
        };
      }
    ).chrome?.permissions;
    if (typeof permissions?.request !== "function") return false;
    // Must be the first await in the click handler so the user gesture remains valid.
    return await permissions.request({ permissions: ["offscreen"] });
  } catch {
    return false;
  }
}

async function confirmRecording(): Promise<void> {
  const consent = recordingConsent;
  if (state.busy || !consent) return;
  let release = false;
  setBusy(true);
  try {
    if (consent.video && !await requestRecordingPermissionsFromGesture()) {
      setStatus(recordStatus, t("record.permissionNeeded", undefined, state.language), "error");
      return;
    }
    release = consent.video;
    if (recordingConsent !== consent) return;
    resetConsent();
    const response = await send<{ status: RecordingStatus }>({
      type: consent.video ? MSG.recordingStart : MSG.traceStart,
      userInitiated: true,
      target: consent.target,
      attachTrace: consent.attachTrace,
    });
    if (response.ok) release = false;
    await reloadState();
    state.recordListSignature = "";
    renderAll();
    if (!response.ok) {
      setStatus(recordStatus, describeError(response.error, state.language), "error");
      return;
    }
    if (state.recordingStatus.state === "recording") {
      setStatus(recordStatus, t(consent.video ? "record.recordingStarted" : "record.traceStarted", undefined, state.language), "ok");
    }
  } catch (error) {
    setStatus(recordStatus, redactSecrets(errorMessage(error)), "error");
  } finally {
    if (release) await send({ type: MSG.recordingReleaseUnused });
    if (recordingConsent === consent) resetConsent();
    setBusy(false);
    if (!recordStopButton.hidden) recordStopButton.focus();
    else (consent.video ? recordStartButton : traceStartButton).focus();
  }
}

async function handleRecordingStop(): Promise<void> {
  if (state.busy) return;
  setBusy(true);
  try {
    const kind = state.recordingStatus.kind;
    const response = await send<{ status: RecordingStatus }>(
      kind === "trace"
        ? { type: MSG.traceStop }
        : { type: MSG.recordingStop, kind },
    );
    await reloadState();
    state.recordListSignature = "";
    renderAll();
    if (!response.ok) {
      setStatus(recordStatus, describeError(response.error, state.language), "error");
      return;
    }
    setStatus(
      recordDetailStatus,
      response.status.state === "ready"
        ? kind === "trace"
          ? t("record.traceStopped", undefined, state.language)
          : t("record.savedLocally", undefined, state.language)
        : t("record.indicatorProcessing", undefined, state.language),
      response.status.state === "ready" ? "ok" : undefined,
    );
  } catch (error) {
    setStatus(recordStatus, redactSecrets(errorMessage(error)), "error");
  } finally {
    setBusy(false);
  }
}

async function handleRecordingCancel(): Promise<void> {
  if (state.busy) return;
  setBusy(true);
  try {
    const response = await send<{ status: RecordingStatus }>({ type: MSG.recordingCancel });
    await reloadState();
    state.recordListSignature = "";
    renderAll();
    if (!response.ok) {
      setStatus(recordStatus, describeError(response.error, state.language), "error");
      return;
    }
    setStatus(recordStatus, t("record.discarded", undefined, state.language), "ok");
  } finally {
    setBusy(false);
  }
}

async function handleRecordingSubmit(): Promise<void> {
  const item = activeRecordingItem();
  if (!item || state.busy || (item.kind === "video" && !preview.hasMedia)) return;
  const scope = edits;
  const language = state.language;
  if (!state.config.connected) {
    setStatus(recordDetailStatus, t("error.notConnected", undefined, language), "warn");
    return;
  }
  const createTask = createTaskCheckbox.checked;
  const title = taskTitleInput.value.trim();
  if (createTask && !title) {
    setStatus(recordDetailStatus, t("destination.taskRequired", undefined, language), "warn");
    taskTitleInput.focus();
    return;
  }
  setBusy(true);
  recordDetailStatus.textContent = "";
  try {
    const pending = scope.tail;
    await pending;
    if (scope !== edits || activeRecordingItem()?.draft_id !== item.draft_id) return;
    if (pending !== scope.tail || hasUnsaved(item.draft_id)) {
      setStatus(recordDetailStatus, t("error.unknown", undefined, language), "error");
      return;
    }
    if (!canSubmit(item.draft_id)) {
      renderAll();
      setStatus(recordDetailStatus, t("error.uploadReview", undefined, language), "warn");
      return;
    }
    const description = activeRecordingItem()?.summary;
    connectPanel();
    const response = await send<{
      result: { capture_id: string; round_id: string | null };
      recording_id: string;
      receipt: UploadReceipt;
    }>({
      type: MSG.apiSubmitRecording,
      recordingId: item.draft_id,
      ...(state.config.project_id ? { projectId: state.config.project_id } : {}),
      taskId: createTask ? null : taskSelect.value || null,
    });
    await reloadState();
    state.recordListSignature = "";
    renderAll();
    if (scope !== edits) return;
    if (!response.ok && response.error.code === "upload_cancelled") {
      if (!queueItemFor(state.queue, item.draft_id)) setStatus(recordDetailStatus, t("upload.stopped", undefined, language));
      return;
    }
    if (!response.ok) {
      setStatus(
        recordDetailStatus,
        describeError(response.error, language),
        "error",
      );
      return;
    }
    setStatus(recordStatus, t("record.sent", undefined, language), "ok");
    if (createTask) {
      await runReceiptTask({
        type: MSG.apiCreateTaskFromCapture,
        captureId: response.result.capture_id,
        title,
        ...(description ? { description } : {}),
      });
    }
  } catch (error) {
    if (scope === edits) setStatus(recordDetailStatus, redactSecrets(errorMessage(error)), "error");
  } finally {
    setBusy(false);
  }
}

async function handleRecordingDiscard(): Promise<void> {
  const item = activeRecordingItem();
  if (!item || state.busy) return;
  if (!state.recordDiscardArmed) {
    state.recordDiscardArmed = true;
    recordDiscardButton.classList.add("is-armed");
    recordDiscardButton.textContent = t("record.confirmDiscard", undefined, state.language);
    state.recordDiscardTimer = window.setTimeout(resetRecordDiscardArm, 4000);
    return;
  }
  resetRecordDiscardArm();
  setBusy(true);
  try {
    const response = await send<{ store: RecordingStore }>({
      type: MSG.recordingDelete,
      recordingId: item.draft_id,
    });
    if (!response.ok) {
      setStatus(recordDetailStatus, describeError(response.error, state.language), "error");
      return;
    }
    await reloadState();
    state.recordListSignature = "";
    state.timeline.draftId = null;
    renderAll();
    setStatus(recordStatus, t("record.discarded", undefined, state.language), "ok");
  } finally {
    setBusy(false);
  }
}

// ------------------------------------------------------------------ connection actions

let taskGeneration = 0;
function invalidateEdits(): void {
  uploadRead++;
  activeUploads.clear();
  edits = newEditScope();
  state.listSignature = state.recordListSignature = "";
  delete draftCard.dataset.draftId;
  delete recordDetail.dataset.draftId;
  renderTrace(null);
  state.timeline.draftId = null;
  timelineStatus.textContent = "";
}

function applyConnection(config: ConnectionConfig): void {
  const previous = state.config;
  state.config = config;
  if (sameConnection(previous, config)) return;
  clearSheet();
  resetConsent();
  invalidateEdits();
  taskGeneration++;
  state.tasks = [];
  state.tasksProjectId = state.tasksError = state.selectedTaskId = null;
  state.tasksLoading = false;
  state.receipts = { schema_version: 1, receipts: [] };
  renderReceipt();
  state.queue = { schema_version: 1, items: [] };
  taskTitleInput.value = receiptTaskTitle.value = "";
  // Change the destination and clear its token together. Unrelated draft
  // writes must never redirect credentials being entered in the form.
  patInput.value = "";
  serverInput.value = config.server_url;
  connectionStatus.textContent = "";
  receiptStatus.textContent = draftStatus.textContent = recordDetailStatus.textContent = "";
  createTaskCheckbox.checked = false;
  discussion.render(undefined, null, state.language);
  resetClearArm();
}

async function refreshTasks(): Promise<void> {
  const generation = ++taskGeneration;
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
  if (taskGeneration !== generation) return;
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
    if (state.selectedTaskId && !response.tasks.some(task => task.id === state.selectedTaskId)) {
      state.selectedTaskId = null;
    }
  }
  renderDestination();
  renderReceipt();
  updateControls();
}

async function processQueue(retryAll: boolean, announce = false): Promise<boolean> {
  if (!state.config.connected || state.busy) return false;
  if (!queueSummaryModel(state.queue, Date.now(), state.language).retryEnabled) {
    renderAll();
    return false;
  }
  connectPanel();
  const scope = edits;
  if (announce) setStatus(settingsStatus, t("settings.processingQueue", undefined, state.language));
  const response = await send<{
    processed: number;
    sent: string[];
    failed: number;
    remaining: number;
    next_retry_at: number | null;
  }>({ type: MSG.apiProcessQueue, retryAll });
  await reloadState();
  if (scope !== edits) return false;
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
        ? t("settings.queueSent", { count: response.sent.length }, state.language)
        : queueSummaryModel(state.queue, Date.now(), state.language).text,
      response.sent.length > 0 ? "ok" : undefined,
    );
  }
  return true;
}

async function handleConnect(): Promise<void> {
  if (state.busy) return;
  const language = state.language;
  setBusy(true);
  let accepted;
  try {
    // Pairing module validates input, requests host permission for this origin only (first await
    // in the user gesture) and stores the config in chrome.storage.local.
    accepted = await acceptPairingConfig({
      serverUrl: serverInput.value.trim(),
      token: patInput.value.trim(),
      savedToken: state.config.token,
      savedServerUrl: state.config.server_url,
      expected: state.config,
    });
  } catch (error) {
    if (
      error instanceof ConfigError &&
      (error.code === "host_permission_required" || error.code === "permission_failed")
    ) {
      let origin = "";
      try {
        origin = new URL(serverInput.value.trim()).origin;
      } catch {
        origin = serverInput.value.trim();
      }
      setStatus(
        connectionStatus,
        t("conn.hostPermissionRequired", { origin }, language),
        "warn",
      );
    } else {
      setStatus(connectionStatus, connectErrorMessage(error, language), "error");
    }
    setBusy(false);
    return;
  }
  try {
    applyConnection(accepted.config);
    serverInput.value = state.config.server_url;
    patInput.value = "";
    renderConnection();
    setStatus(connectionStatus, t("conn.checking", undefined, language));
    // Token stays in background storage; the message carries no token.
    const response = await send<{ result: ConnectionTestResult }>({
      type: MSG.apiTestConnection,
    });
    await reloadState();
    if (state.config.server_url !== accepted.config.server_url ||
        (state.config.token && state.config.token !== accepted.config.token)) return;
    if (!response.ok) {
      renderAll();
      const message = describeError(response.error, language);
      setStatus(
        connectionStatus,
        state.config.token ? t("conn.savedUnverified", { message }, language) : message,
        "error",
      );
      return;
    }
    if (!state.config.connected || state.config.profile?.account_id !== response.result.auth.account_id) return;
    const verified = state.config;
    state.listSignature = "";
    renderAll();
    await refreshTasks();
    if (!sameConnection(verified, state.config)) return;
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
  try {
    await disconnectConfig(undefined, state.config);
    await reloadState();
    patInput.value = "";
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
  if (projectId === state.config.project_id) return;
  try {
    await setSelectedProject(projectId, undefined, state.config);
    await reloadState();
  } catch (error) {
    setStatus(connectionStatus, connectErrorMessage(error, state.language), "error");
    renderAll();
    return;
  }
  renderAll();
  await refreshTasks();
}

async function handleTaskChange(): Promise<void> {
  if (state.busy) return;
  const taskId = taskSelect.value || null;
  if (taskId && !state.tasks.some(task => task.id === taskId)) return;
  state.selectedTaskId = taskId;
  const draft = activeDraft(state.store) ?? activeRecordingItem();
  if (!draft || !state.config.project_id) return;
  const generation = taskGeneration;
  const response = await send({
    ...(draft.kind === "screenshot"
      ? { type: MSG.draftSetDestination, draftId: draft.draft_id }
      : { type: MSG.recordingSetDestination, recordingId: draft.draft_id }),
    projectId: state.config.project_id,
    taskId,
  });
  if (generation !== taskGeneration || taskId !== state.selectedTaskId) return;
  if (!response.ok) {
    state.selectedTaskId = null;
    renderTaskSelect();
    setStatus(tasksStatus, describeError(response.error, state.language), "error");
    return;
  }
  await reloadState();
  renderAll();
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

let currentRead: Promise<void> | undefined;
let requestedRead = 0;
function reloadState(): Promise<void> {
  // Only one set of large screenshots needs to be hydrated at a time.
  requestedRead++;
  return currentRead ??= readLatestState();
}

async function readLatestState(): Promise<void> {
  try {
    for (;;) {
      const request = requestedRead;
      const [config, store, queue, receipts, recordingStore, recordingStatus] = await Promise.all([
        loadConfig(), loadDraftStore(), loadQueueStore(), loadReceiptStore(), loadRecordingStore(), loadRecordingStatus(),
      ]);
      if (request !== requestedRead) continue;
      applyConnection(config);
      const before = activeDraft(state.store) ?? activeRecordingItem();
      Object.assign(state, visibleDrafts(store, recordingStore, queue, config));
      state.receipts = receiptsForConnection(receipts, config);
      renderReceipt();
      const active = activeDraft(state.store) ?? activeRecordingItem();
      if (before?.draft_id !== active?.draft_id) {
        state.selectedTaskId = active?.project_id === config.project_id ? active.task_id : null;
      }
      state.recordingStatus = recordingStatus;
      return;
    }
  } finally {
    currentRead = undefined;
  }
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
  await reloadState();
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
  const scope = edits;
  const language = state.language;
  const createTask = createTaskCheckbox.checked;
  const title = taskTitleInput.value.trim();
  if (createTask && !title) {
    setStatus(draftStatus, t("destination.taskRequired", undefined, language), "warn");
    taskTitleInput.focus();
    return;
  }
  const selectedTaskId = taskSelect.value || null;
  setBusy(true);
  draftStatus.textContent = "";
  try {
    const pending = scope.tail;
    await pending;
    if (scope !== edits || activeDraft(state.store)?.draft_id !== draft.draft_id) return;
    if (pending !== scope.tail || hasUnsaved(draft.draft_id)) {
      setStatus(draftStatus, t("error.unknown", undefined, language), "error");
      return;
    }
    if (!canSubmit(draft.draft_id)) {
      renderAll();
      setStatus(draftStatus, t("error.uploadReview", undefined, language), "warn");
      return;
    }
    const description = activeDraft(state.store)?.summary;
    connectPanel();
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
    if (scope !== edits) return;
    state.listSignature = "";
    draftStatus.textContent = "";
    renderAll();
    if (!response.ok && response.error.code === "upload_cancelled") {
      if (!queueItemFor(state.queue, draft.draft_id)) setStatus(draftStatus, t("upload.stopped", undefined, language));
      return;
    }
    if (!response.ok) {
      setStatus(draftStatus, describeError(response.error, language), "error");
      return;
    }
    setStatus(captureStatus, t("capture.sent", undefined, language), "ok");
    if (createTask) {
      await runReceiptTask({
        type: MSG.apiCreateTaskFromCapture,
        captureId: response.result.capture_id,
        title,
        ...(description ? { description } : {}),
      });
    } else {
      setStatus(draftStatus, t("capture.sent", undefined, language), "ok");
    }
  } catch (error) {
    if (scope === edits) setStatus(draftStatus, redactSecrets(errorMessage(error)), "error");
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
  if (state.busy || state.hasHidden || !hasLocalData()) return;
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

async function runReceiptTask(message: RuntimeMessage & { captureId: string }): Promise<void> {
  const scope = edits;
  const generation = receiptHistory.generation;
  const current = () => scope === edits && generation === receiptHistory.generation &&
    editableReceipt?.capture_id === message.captureId;
  try {
    const response = await send<{ result: { task_title: string } }>(message);
    if (scope !== edits) return;
    // Storage notifications may lag the network response, including failures.
    await reloadState();
    renderAll();
    if (!current()) return;
    if (!response.ok) {
      setStatus(receiptStatus, redactSecrets(describeError(response.error, state.language), [state.config.token]), "error");
      return;
    }
    const text = message.type === MSG.apiAttachCapture
      ? t("receipt.taskAttached", undefined, state.language)
      : t("receipt.taskCreated", { title: redactSecrets(response.result.task_title, [state.config.token]) }, state.language);
    setStatus(receiptStatus, text, "ok");
    await refreshTasks();
  } catch {
    if (current()) setStatus(receiptStatus, t("error.unknown", undefined, state.language), "error");
  }
}

async function handleReceiptCreateTask(): Promise<void> {
  if (state.busy) return;
  const latest = editableReceipt;
  if (!latest) return;
  const title = receiptTaskTitle.value.trim();
  if (!title) {
    setStatus(receiptStatus, t("destination.taskRequired", undefined, state.language), "warn");
    return;
  }
  setBusy(true);
  try {
    await runReceiptTask({
      type: MSG.apiCreateTaskFromCapture,
      captureId: latest.capture_id,
      ...discussion.approval(latest),
      title,
    });
  } finally {
    setBusy(false);
  }
}

async function handleReceiptAttachTask(): Promise<void> {
  if (state.busy) return;
  const latest = editableReceipt;
  if (!latest) return;
  const taskId = taskSelect.value;
  if (!taskId) {
    setStatus(receiptStatus, t("receipt.selectTaskFirst", undefined, state.language), "warn");
    return;
  }
  const selectedTask = state.tasks.find((task) => task.id === taskId);
  setBusy(true);
  try {
    await runReceiptTask({
      type: MSG.apiAttachCapture,
      captureId: latest.capture_id,
      taskId,
      ...(selectedTask ? { taskTitle: selectedTask.title } : {}),
      ...(latest.page_title ? { summary: latest.page_title } : {}),
    });
  } finally {
    setBusy(false);
  }
}

// ------------------------------------------------------------------ offline export/import

function downloadFile(filename: string, blob: Blob): void {
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  try {
    anchor.href = url;
    anchor.download = filename;
    anchor.rel = "noopener";
    document.body.append(anchor);
    anchor.click();
  } finally {
    anchor.remove();
    window.setTimeout(() => URL.revokeObjectURL(url), 30_000);
  }
}

async function handleExportBundle(review = false): Promise<void> {
  if (state.busy || state.store.unavailable_count) return;
  const config = state.config;
  const scope = edits;
  const pending = scope.tail;
  const check = () => {
    if (scope !== edits || pending !== scope.tail || state.store.unavailable_count ||
        state.store.drafts.some(draft => hasUnsaved(draft.draft_id)) ||
        allRecordingItems(state.recordingStore).some(item => hasUnsaved(item.draft_id))) throw new Error();
  };
  // Share the pairing writer's lock only for the last local check and click.
  // Media reads, archive generation and runtime messages happen outside it.
  const publish = async (action: () => void) => {
    const commit = async () => {
      if (!sameConnection(config, await loadConfig())) throw new Error();
      check();
      action();
    };
    if (globalThis.navigator?.locks) await navigator.locks.request(CONFIG_STORAGE_KEY, commit);
    else await commit();
  };
  const language = state.language;
  setBusy(true);
  setStatus(settingsStatus, t("settings.preparing", undefined, language));
  try {
    await pending;
    check();
    await reloadState();
    check();
    const version = chrome.runtime.getManifest().version;
    const recordings = allRecordingItems(state.recordingStore);
    const count = recordings.length + state.store.drafts.length;
    if (!count) {
      setStatus(settingsStatus, t("settings.exportEmpty", undefined, language), "warn");
      return;
    }
    if (review) {
      // Build alongside the download link. Large blobs must never cross
      // chrome.runtime's JSON message channel or be converted to data URLs.
      const bundle = buildOfflineBundle(state.store.drafts, { version, recordings });
      const zip = await reviewArchive(bundle, new IndexedDbRecordingMediaStore());
      const name = offlineBundleFilename(bundle.exported_at).replace("offline-", "review-").replace(/\.json$/, ".zip");
      await publish(() => {
        downloadFile(name, zip);
        setStatus(settingsStatus, t("settings.reviewReady", { count }, language), "ok");
      });
      return;
    }
    const response = await send<{ filename: string; json: string; count: number; omitted: number }>({
      type: MSG.draftExportBundle,
    });
    const blob = response.ok ? new Blob([response.json], { type: "application/json" }) : null;
    await publish(() => {
      if (!response.ok) {
        setStatus(settingsStatus, redactSecrets(describeError(response.error, language), [config.token]), "error");
        return;
      }
      downloadFile(response.filename, blob!);
      const key = response.omitted ? "settings.omitted" : response.count === 1 ? "settings.exported" : "settings.exportedMany";
      setStatus(settingsStatus, t(key, { count: response.omitted || response.count }, language), response.omitted ? "warn" : "ok");
    });
  } catch {
    if (scope === edits) setStatus(settingsStatus, t(review ? "settings.reviewFailed" : "error.unknown", undefined, language), "error");
  } finally {
    if (scope !== edits) settingsStatus.textContent = "";
    setBusy(false);
  }
}

async function handleImportFile(): Promise<void> {
  const file = importFileInput.files?.[0];
  if (!file || state.busy || state.store.unavailable_count) return;
  const language = state.language;
  setBusy(true);
  try {
    if (file.size > MAX_BUNDLE_BYTES) {
      setStatus(settingsStatus, t("settings.tooLarge", undefined, language), "error");
      return;
    }
    const json = await file.text();
    const response = await send<{
      imported_count: number;
      imported_recordings_count?: number;
    }>({
      type: MSG.draftImportBundle,
      json,
      countOnly: true,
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
    state.recordListSignature = "";
    renderAll();
    setStatus(
      settingsStatus,
      t(
        "settings.imported",
        { count: response.imported_count + (response.imported_recordings_count ?? 0) },
        language,
      ),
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
    RECEIPTS_STORAGE_KEY in changes ||
    RECORDINGS_STORAGE_KEY in changes ||
    RECORDING_STATE_STORAGE_KEY in changes;
  if (!relevant) return;
  if (CONFIG_STORAGE_KEY in changes || RECEIPTS_STORAGE_KEY in changes) clearSheet();
  // Coalesced reads can skip an intermediate account entirely (A → B → A).
  // Invalidate queued work as soon as the change is observed.
  const change = changes[CONFIG_STORAGE_KEY];
  if (change && (!change.newValue || !sameConnection(state.config, change.newValue as ConnectionConfig))) {
    invalidateEdits();
    state.receipts = { schema_version: 1, receipts: [] };
    renderReceipt();
  }
  void reloadState().then(() => {
    renderAll();
    if (CONFIG_STORAGE_KEY in changes && !state.busy && state.config.connected) void refreshTasks();
    if (CONFIG_STORAGE_KEY in changes || QUEUE_STORAGE_KEY in changes) void refreshUploads();
  }).catch(() => setStatus(settingsStatus, t("error.unknown", undefined, state.language), "error"));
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
    queueTextEdit(draft.draft_id, null, draftSummary.value, false);
  });
  receiptSelect.addEventListener("change", () => {
    renderReceipt(receiptSelect.value);
    updateControls();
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
  exportReviewButton.addEventListener("click", () => {
    void handleExportBundle(true);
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
  recordStartButton.addEventListener("click", () => {
    void reviewRecording(true);
  });
  recordConfirmButton.addEventListener("click", () => {
    void confirmRecording();
  });
  recordBackButton.addEventListener("click", () => resetConsent(true));
  tracePrev.addEventListener("click", () => renderTrace(activeRecordingItem(), -1));
  traceNext.addEventListener("click", () => renderTrace(activeRecordingItem(), 1));
  recordConfirmation.addEventListener("keydown", event => {
    if (event.key === "Escape" && !state.busy) {
      event.preventDefault();
      resetConsent(true);
    }
  });
  recordStopButton.addEventListener("click", () => {
    void handleRecordingStop();
  });
  recordCancelButton.addEventListener("click", () => {
    void handleRecordingCancel();
  });
  traceStartButton.addEventListener("click", () => {
    void reviewRecording(false);
  });
  recordSubmitButton.addEventListener("click", () => {
    void handleRecordingSubmit();
  });
  recordDiscardButton.addEventListener("click", () => {
    void handleRecordingDiscard();
  });
  recordSummary.addEventListener("change", () => {
    const item = activeRecordingItem();
    const summary = recordSummary.value;
    if (item) queueTextEdit(item.draft_id, null, summary, true);
  });
  window.addEventListener("pagehide", preview.close);
  window.addEventListener("pagehide", clearSheet);
  timelinePlay.addEventListener("click", () => void preview.toggle());
  function step(direction: -1 | 1): void {
    const draft = activeVideoDraft();
    if (!draft || !preview.ready()) return;
    seekTimeline(stepFrameTime(preview.position(), direction, draft.media.fps, draft.media.duration_ms));
  }
  timelinePrevFrame.addEventListener("click", () => step(-1));
  timelineNextFrame.addEventListener("click", () => step(1));
  timelineZoomIn.addEventListener("click", () => {
    const draft = activeVideoDraft();
    if (!draft) return;
    state.timeline.view = zoomTimelineAt(
      state.timeline.view,
      1.5,
      state.timeline.currentMs,
      draft.media.duration_ms,
    );
    renderTimeline(draft);
  });
  timelineZoomOut.addEventListener("click", () => {
    const draft = activeVideoDraft();
    if (!draft) return;
    state.timeline.view = zoomTimelineAt(
      state.timeline.view,
      1 / 1.5,
      state.timeline.currentMs,
      draft.media.duration_ms,
    );
    renderTimeline(draft);
  });
  timelineZoomReset.addEventListener("click", () => {
    const draft = activeVideoDraft();
    if (!draft) return;
    state.timeline.view = resetTimelineView();
    renderTimeline(draft);
  });
  const scrub = () => seekTimeline(Number(timelineScrub.value));
  timelineScrub.addEventListener("input", scrub);
  timelineScrub.addEventListener("change", scrub);
  timelineTrack.addEventListener("keydown", (event) => {
    const draft = activeVideoDraft();
    if (!draft) return;
    const key = typeof event.key === "string" ? event.key : "";
    if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(key)) return;
    event.preventDefault();
    seekTimeline(timelineKeyStep(
      preview.ready() ? preview.position() : state.timeline.currentMs,
      key,
      draft.media.fps,
      draft.media.duration_ms,
      event.shiftKey === true,
    ));
  });
  timelineAddMarker.addEventListener("click", () => {
    const draft = activeVideoDraft();
    const position = preview.ready() ? preview.position() : state.timeline.currentMs;
    if (draft) queueRecordingEdit(draft.draft_id, () => addMarkerAtPlayhead(position));
  });
  timelineAddRange.addEventListener("click", () => {
    const draft = activeVideoDraft();
    if (draft) queueRecordingEdit(draft.draft_id, addRangeFromInputs);
  });
  timelineUndo.addEventListener("click", () => {
    restoreRecordingAnnotations("undo");
  });
  timelineRedo.addEventListener("click", () => {
    restoreRecordingAnnotations("redo");
  });
  chrome.storage.onChanged.addListener(onStorageChanged);
  chrome.tabs.onActivated.addListener(() => {
    resetConsent();
    void refreshTabContext();
  });
  chrome.tabs.onUpdated.addListener((tabId, changeInfo) => {
    if ((changeInfo.status === "loading" || changeInfo.url !== undefined) &&
        (!recordingConsent || recordingConsent.target.id === tabId)) resetConsent();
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
  try {
    connectPanel();
  } catch {
    // runtime.connect unavailable in minimal harnesses
  }
  wire();
  renderAll();
  void refreshUploads();
  await refreshTabContext();
  if (state.config.connected) {
    await refreshTasks();
    if (state.queue.items.length > 0) void processQueue(false);
  }
}

void init().catch((error: unknown) => {
  setStatus(connectionStatus, errorMessage(error), "error");
});
