/**
 * Atrium Capture side panel: connection (server URL + scoped PAT), screenshot capture trigger,
 * draft annotation list with panel notes, and provisional submit. Drafts live in
 * chrome.storage.local; all server requests are routed through the background service worker.
 */
import type { Annotation, AnnotationStyle, CaptureDraft } from "@atrium/annotations";
import type { ConnectionTestResult } from "../lib/api.ts";
import {
  loadConfig,
  normalizeServerUrl,
  requestOriginPermission,
  removeOriginPermission,
  saveConfig,
  setConnectionState,
  disconnectConfig,
  validatePat,
  type ConnectionConfig,
} from "../lib/config.ts";
import {
  DRAFTS_STORAGE_KEY,
  MAX_LOCAL_DRAFTS,
  activeDraft,
  loadDraftStore,
  normalizeDraftStore,
  type DraftStore,
} from "../lib/drafts.ts";
import {
  MSG,
  type MessageResponse,
  type RuntimeMessage,
} from "../lib/messages.ts";
import { redactSecrets } from "../lib/redaction.ts";

const THEME_STORAGE_KEY = "atrium:theme";

function byId<T extends HTMLElement>(id: string): T {
  const element = document.getElementById(id);
  if (!element) throw new Error(`Missing element #${id}`);
  return element as T;
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : "Unexpected error.";
}

const serverInput = byId<HTMLInputElement>("server-url");
const patInput = byId<HTMLInputElement>("pat-token");
const connectionForm = byId<HTMLFormElement>("connection-form");
const connectButton = byId<HTMLButtonElement>("connect-button");
const disconnectButton = byId<HTMLButtonElement>("disconnect-button");
const connectionStatus = byId<HTMLParagraphElement>("connection-status");
const connectionPill = byId<HTMLSpanElement>("connection-pill");
const connectionSummary = byId<HTMLSpanElement>("connection-summary");
const themeToggle = byId<HTMLButtonElement>("theme-toggle");

const tabContext = byId<HTMLParagraphElement>("tab-context");
const captureButton = byId<HTMLButtonElement>("capture-button");
const captureStatus = byId<HTMLParagraphElement>("capture-status");

const draftCard = byId<HTMLElement>("draft-card");
const draftMeta = byId<HTMLSpanElement>("draft-meta");
const draftContext = byId<HTMLParagraphElement>("draft-context");
const draftOfflineNote = byId<HTMLParagraphElement>("draft-offline-note");
const annotationList = byId<HTMLDivElement>("annotation-list");
const annotationEmpty = byId<HTMLParagraphElement>("annotation-empty");
const draftSummary = byId<HTMLTextAreaElement>("draft-summary");
const reopenButton = byId<HTMLButtonElement>("reopen-overlay");
const submitButton = byId<HTMLButtonElement>("submit-capture");
const discardButton = byId<HTMLButtonElement>("discard-draft");
const draftStatus = byId<HTMLParagraphElement>("draft-status");

const statusBarText = byId<HTMLSpanElement>("status-bar-text");
const statusBarVersion = byId<HTMLSpanElement>("status-bar-version");

let config: ConnectionConfig;
let store: DraftStore;
let busy = false;
let listSignature = "";
let discardArmed = false;
let discardTimer: number | undefined;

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

// ------------------------------------------------------------------ theme

function currentTheme(): "dark" | "light" {
  return document.documentElement.dataset.atriumTheme === "atrium-light" ? "light" : "dark";
}

function applyTheme(theme: "dark" | "light"): void {
  document.documentElement.dataset.atriumTheme = theme === "light" ? "atrium-light" : "atrium-dark";
  try {
    localStorage.setItem(THEME_STORAGE_KEY, theme);
  } catch {
    // localStorage may be unavailable in locked-down profiles
  }
  themeToggle.textContent = theme === "light" ? "Dark" : "Light";
  themeToggle.title = theme === "light" ? "Switch to Atrium Dark" : "Switch to Atrium Light";
  themeToggle.setAttribute("aria-label", themeToggle.title);
}

// ------------------------------------------------------------------ connection

function updateSubmitButton(): void {
  const draft = activeDraft(store);
  submitButton.disabled = busy || !draft || !config.connected;
  submitButton.title = config.connected ? "" : "Connect to Atrium to send drafts.";
}

function renderConnection(): void {
  if (config.connected) {
    connectionPill.textContent = "Connected";
    connectionPill.className = "pill pill--ok";
    try {
      connectionSummary.textContent = new URL(config.server_url).host;
    } catch {
      connectionSummary.textContent = "Connected";
    }
  } else if (config.token) {
    connectionPill.textContent = "Unverified";
    connectionPill.className = "pill pill--warn";
    connectionSummary.textContent = "Token saved — not verified";
  } else {
    connectionPill.textContent = "Offline";
    connectionPill.className = "pill pill--neutral";
    connectionSummary.textContent = "Not connected";
  }
  disconnectButton.hidden = !config.token;
  patInput.placeholder = config.token ? "Saved token (enter a new one to replace)" : "atr_pat_…";
  updateSubmitButton();
}

function setBusy(value: boolean): void {
  busy = value;
  connectButton.disabled = value;
  captureButton.disabled = value;
  reconnectDraftButtons();
}

function reconnectDraftButtons(): void {
  const hasDraft = activeDraft(store) !== null;
  reopenButton.disabled = busy || !hasDraft;
  discardButton.disabled = busy || !hasDraft;
  updateSubmitButton();
}

function projectLabel(project: { id: string; name?: unknown; slug?: unknown } | undefined): string {
  if (!project) return "";
  if (typeof project.name === "string" && project.name) return project.name;
  if (typeof project.slug === "string" && project.slug) return project.slug;
  return project.id;
}

async function handleConnect(): Promise<void> {
  if (busy) return;
  const serverUrlRaw = serverInput.value.trim();
  const tokenRaw = patInput.value.trim() || config.token;
  let serverUrl: string;
  let token: string;
  try {
    serverUrl = normalizeServerUrl(serverUrlRaw);
    token = validatePat(tokenRaw);
  } catch (error) {
    setStatus(connectionStatus, errorMessage(error), "error");
    return;
  }
  setBusy(true);
  try {
    let granted = false;
    try {
      // Must be the first await in the click/submit gesture for chrome.permissions.request.
      granted = await requestOriginPermission(serverUrl);
    } catch (error) {
      setStatus(connectionStatus, errorMessage(error), "error");
      return;
    }
    if (!granted) {
      setStatus(
        connectionStatus,
        `Host permission for ${new URL(serverUrl).origin} is required to connect.`,
        "warn",
      );
      return;
    }
    try {
      config = await saveConfig({ server_url: serverUrl, token, connected: false });
    } catch (error) {
      setStatus(connectionStatus, errorMessage(error), "error");
      return;
    }
    serverInput.value = config.server_url;
    patInput.value = "";
    renderConnection();
    setStatus(connectionStatus, "Checking Atrium…");
    const response = await send<{ result: ConnectionTestResult }>({
      type: MSG.apiTestConnection,
      server_url: config.server_url,
      token: config.token,
    });
    if (!response.ok) {
      setStatus(
        connectionStatus,
        `Saved, but connection failed: ${response.error.message}`,
        "error",
      );
      return;
    }
    const projects = response.result.projects;
    config = await setConnectionState({
      connected: true,
      connected_at: new Date().toISOString(),
      project_id: projects[0]?.id ?? null,
    });
    renderConnection();
    renderDraft();
    const first = projectLabel(projects[0]);
    const host = new URL(config.server_url).host;
    setStatus(
      connectionStatus,
      `Connected to ${host}${first ? ` — ${first}` : ""} (${projects.length} project${projects.length === 1 ? "" : "s"}).`,
      "ok",
    );
  } catch (error) {
    setStatus(connectionStatus, errorMessage(error), "error");
  } finally {
    setBusy(false);
  }
}

async function handleDisconnect(): Promise<void> {
  if (busy) return;
  setBusy(true);
  const previousUrl = config.server_url;
  try {
    config = await disconnectConfig();
    patInput.value = "";
    try {
      await removeOriginPermission(previousUrl);
    } catch {
      // permission may already be gone
    }
    renderConnection();
    renderDraft();
    setStatus(
      connectionStatus,
      "Disconnected. The saved token was removed from this browser profile.",
      "ok",
    );
  } catch (error) {
    setStatus(connectionStatus, errorMessage(error), "error");
  } finally {
    setBusy(false);
  }
}

// ------------------------------------------------------------------ capture + drafts

function shapeLabel(annotation: Annotation): string {
  switch (annotation.type) {
    case "rectangle":
      return "Rectangle";
    case "ellipse":
      return "Ellipse";
    case "arrow":
      return "Arrow";
    case "freehand":
      return "Freehand";
    case "pin":
      return `Pin ${annotation.number}`;
  }
}

function shapeBadge(annotation: Annotation): string {
  switch (annotation.type) {
    case "rectangle":
      return "RECT";
    case "ellipse":
      return "OVAL";
    case "arrow":
      return "ARROW";
    case "freehand":
      return "PEN";
    case "pin":
      return String(annotation.number);
  }
}

function buildAnnotationRow(draftId: string, annotation: Annotation): HTMLElement {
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
  kind.textContent = shapeLabel(annotation);

  const swatch = document.createElement("span");
  swatch.className = "annotation-swatch";
  swatch.style.setProperty("--annotation-color", (annotation.style as AnnotationStyle).color);
  swatch.title = (annotation.style as AnnotationStyle).color;

  head.append(badge, kind, swatch);

  const textarea = document.createElement("textarea");
  textarea.className = "input textarea annotation-note";
  textarea.rows = 2;
  textarea.maxLength = 4000;
  textarea.placeholder = "Add a note for this annotation…";
  textarea.value = annotation.note ?? "";
  textarea.setAttribute("aria-label", `Note for ${shapeLabel(annotation)}`);
  textarea.addEventListener("change", () => {
    void saveNote(draftId, annotation.id, textarea.value);
  });

  row.append(head, textarea);
  return row;
}

async function saveNote(draftId: string, annotationId: string, note: string): Promise<void> {
  setStatus(draftStatus, "Saving note…");
  const response = await send<{ draft: CaptureDraft }>({
    type: MSG.draftUpdateNote,
    draftId,
    annotationId,
    note,
  });
  if (!response.ok) {
    setStatus(draftStatus, response.error.message, "error");
    return;
  }
  setStatus(draftStatus, "Note saved locally.", "ok");
}

function renderDraft(): void {
  const draft = activeDraft(store);
  if (!draft) {
    draftCard.hidden = true;
    annotationList.replaceChildren();
    listSignature = "";
    statusBarText.textContent = "No local drafts";
    reconnectDraftButtons();
    return;
  }
  draftCard.hidden = false;
  const count = draft.annotations.length;
  draftMeta.textContent = `${draft.media.width}×${draft.media.height} px · ${count} annotation${count === 1 ? "" : "s"}`;
  draftContext.textContent = `${draft.page_title || "Untitled"} — ${draft.url}`;
  draftContext.title = draft.url;
  if (config.connected) {
    draftOfflineNote.classList.add("is-connected");
    draftOfflineNote.textContent =
      "Connected. Use Send to Atrium when you are ready to upload this draft.";
  } else {
    draftOfflineNote.classList.remove("is-connected");
    draftOfflineNote.textContent =
      "Saved locally in this browser profile. Connect to send it to Atrium.";
  }

  const signature = `${draft.draft_id}:${draft.annotations
    .map((annotation) => `${annotation.id}:${annotation.type}:${annotation.type === "pin" ? annotation.number : ""}`)
    .join("|")}`;
  if (signature !== listSignature) {
    listSignature = signature;
    annotationList.replaceChildren(
      ...draft.annotations.map((annotation) => buildAnnotationRow(draft.draft_id, annotation)),
    );
  } else {
    // Same rows: refresh note values that are not currently being edited.
    const rows = annotationList.querySelectorAll<HTMLElement>(".annotation-row");
    draft.annotations.forEach((annotation, index) => {
      const row = rows[index];
      const textarea = row?.querySelector<HTMLTextAreaElement>("textarea");
      if (textarea && document.activeElement !== textarea && textarea.value !== (annotation.note ?? "")) {
        textarea.value = annotation.note ?? "";
      }
    });
  }
  annotationEmpty.hidden = count > 0;
  if (document.activeElement !== draftSummary && draftSummary.value !== draft.summary) {
    draftSummary.value = draft.summary;
  }
  statusBarText.textContent = `${store.drafts.length} / ${MAX_LOCAL_DRAFTS} local draft${store.drafts.length === 1 ? "" : "s"}`;
  reconnectDraftButtons();
  if (draft.upload_state === "failed" && draft.last_error && !draftStatus.textContent) {
    setStatus(draftStatus, `Last upload failed: ${draft.last_error}`, "error");
  }
}

async function refreshTabContext(): Promise<void> {
  try {
    const [tab] = await chrome.tabs.query({ active: true, lastFocusedWindow: true });
    if (!tab) {
      tabContext.textContent = "No active tab.";
      return;
    }
    const url = tab.url ?? "";
    const title = tab.title ?? "Untitled";
    if (/^https?:\/\//i.test(url)) {
      tabContext.textContent = `${title} — ${url}`;
      tabContext.title = url;
    } else {
      tabContext.textContent = "Cannot capture this page. Open an http(s) page.";
      tabContext.title = url;
    }
  } catch {
    tabContext.textContent = "Current tab is unavailable.";
  }
}

async function handleCapture(): Promise<void> {
  if (busy) return;
  setBusy(true);
  setStatus(captureStatus, "Capturing current tab…");
  try {
    const response = await send<{ draft: CaptureDraft; overlayOpen: boolean }>({
      type: MSG.captureScreenshot,
    });
    if (!response.ok) {
      setStatus(captureStatus, response.error.message, "error");
      return;
    }
    store = await loadDraftStore();
    listSignature = "";
    renderDraft();
    if (response.overlayOpen) {
      setStatus(captureStatus, "Overlay opened on the page — draw your annotations.", "ok");
    } else {
      setStatus(
        captureStatus,
        "Screenshot saved as a local draft, but the overlay could not open on this page.",
        "warn",
      );
    }
  } catch (error) {
    setStatus(captureStatus, errorMessage(error), "error");
  } finally {
    setBusy(false);
  }
}

async function handleReopen(): Promise<void> {
  const draft = activeDraft(store);
  if (!draft || busy) return;
  setBusy(true);
  setStatus(draftStatus, "Opening overlay on the active tab…");
  try {
    const response = await send<{ overlayOpen: boolean }>({
      type: MSG.overlayReopen,
      draftId: draft.draft_id,
    });
    if (!response.ok) {
      setStatus(draftStatus, response.error.message, "error");
      return;
    }
    setStatus(draftStatus, "Overlay opened on the page.", "ok");
  } finally {
    setBusy(false);
  }
}

async function handleSubmit(): Promise<void> {
  const draft = activeDraft(store);
  if (!draft || busy) return;
  setBusy(true);
  setStatus(draftStatus, "Sending capture to Atrium…");
  try {
    const response = await send<{ result: Record<string, unknown>; draft_id: string }>({
      type: MSG.apiSubmitCapture,
      draftId: draft.draft_id,
    });
    if (!response.ok) {
      setStatus(draftStatus, response.error.message, "error");
      store = await loadDraftStore();
      renderDraft();
      return;
    }
    store = await loadDraftStore();
    listSignature = "";
    renderDraft();
    setStatus(captureStatus, "Capture sent to Atrium.", "ok");
  } catch (error) {
    setStatus(draftStatus, errorMessage(error), "error");
  } finally {
    setBusy(false);
  }
}

function resetDiscardArm(): void {
  if (discardTimer !== undefined) {
    window.clearTimeout(discardTimer);
    discardTimer = undefined;
  }
  discardArmed = false;
  discardButton.classList.remove("is-armed");
  discardButton.textContent = "Discard";
}

async function handleDiscard(): Promise<void> {
  const draft = activeDraft(store);
  if (!draft || busy) return;
  if (!discardArmed) {
    discardArmed = true;
    discardButton.classList.add("is-armed");
    discardButton.textContent = "Confirm discard";
    discardTimer = window.setTimeout(resetDiscardArm, 4000);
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
      setStatus(draftStatus, response.error.message, "error");
      return;
    }
    store = await loadDraftStore();
    listSignature = "";
    renderDraft();
    setStatus(captureStatus, "Draft discarded.", "ok");
  } catch (error) {
    setStatus(draftStatus, errorMessage(error), "error");
  } finally {
    setBusy(false);
  }
}

// ------------------------------------------------------------------ wiring

function onStorageChanged(
  changes: Record<string, chrome.storage.StorageChange>,
  areaName: string,
): void {
  if (areaName !== "local") return;
  const change = changes[DRAFTS_STORAGE_KEY];
  if (!change) return;
  store = normalizeDraftStore(change.newValue);
  renderDraft();
}

function wire(): void {
  connectionForm.addEventListener("submit", (event) => {
    event.preventDefault();
    void handleConnect();
  });
  disconnectButton.addEventListener("click", () => {
    void handleDisconnect();
  });
  themeToggle.addEventListener("click", () => {
    applyTheme(currentTheme() === "light" ? "dark" : "light");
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
    const draft = activeDraft(store);
    if (!draft) return;
    void (async () => {
      setStatus(draftStatus, "Saving summary…");
      const response = await send<{ draft: CaptureDraft }>({
        type: MSG.draftSetSummary,
        draftId: draft.draft_id,
        summary: draftSummary.value,
      });
      if (!response.ok) {
        setStatus(draftStatus, response.error.message, "error");
        return;
      }
      setStatus(draftStatus, "Saved locally.", "ok");
    })();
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
}

async function init(): Promise<void> {
  try {
    statusBarVersion.textContent = `v${chrome.runtime.getManifest().version}`;
  } catch {
    // manifest unavailable in a bare test harness
  }
  applyTheme(currentTheme());
  wire();
  config = await loadConfig();
  serverInput.value = config.server_url;
  store = await loadDraftStore();
  renderConnection();
  renderDraft();
  await refreshTabContext();
}

void init().catch((error: unknown) => {
  setStatus(connectionStatus, errorMessage(error), "error");
});
