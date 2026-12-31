/**
 * Pure view-model helpers shared by the side panel and its unit tests. Kept DOM-free so intake
 * flows, status badges, queue summaries and localized messages are testable under Node without a
 * browser.
 */
import type { Annotation } from "@atrium/annotations";
import type { TaskSummary } from "./api.ts";
import {
  ConfigError,
  normalizeServerUrl,
  validatePat,
  type ConnectionConfig,
  type ProjectOption,
} from "./config.ts";
import type { CaptureDraft } from "@atrium/annotations";
import { describeError, getLanguage, t, type Language, type MessageKey } from "./i18n.ts";
import { redactSecrets } from "./redaction.ts";
import {
  computeBackoffMs,
  nextRetryAt,
  queueItemForDraft,
  replayHold,
  REPLAY_WINDOW_MS,
  type QueueItem,
  type QueueStore,
  type UploadReceipt,
  type UploadStatus,
} from "./offline.ts";

export type Tone = "neutral" | "ok" | "warn" | "error" | "info";

export function pillClass(tone: Tone): string {
  switch (tone) {
    case "ok":
      return "pill pill--ok";
    case "warn":
      return "pill pill--warn";
    case "error":
      return "pill pill--error";
    case "info":
      return "pill pill--info";
    default:
      return "pill pill--neutral";
  }
}

export interface StatusPillModel {
  text: string;
  className: string;
  summary: string;
  tone: Tone;
}

export function connectionStatusModel(
  config: ConnectionConfig,
  language: Language = getLanguage(),
): StatusPillModel {
  if (config.connected) {
    let summary = t("conn.summaryConnected", undefined, language);
    try {
      summary = new URL(config.server_url).host;
    } catch {
      // keep localized summary
    }
    return {
      text: t("status.connected", undefined, language),
      className: pillClass("ok"),
      summary,
      tone: "ok",
    };
  }
  if (config.token) {
    return {
      text: t("status.unverified", undefined, language),
      className: pillClass("warn"),
      summary: t("conn.summaryUnverified", undefined, language),
      tone: "warn",
    };
  }
  return {
    text: t("status.offline", undefined, language),
    className: pillClass("neutral"),
    summary: t("conn.summaryDisconnected", undefined, language),
    tone: "neutral",
  };
}

export interface ConnectInput {
  serverUrl: string;
  token: string;
  savedToken?: string;
  savedServerUrl?: string;
}

export interface ValidatedConnect {
  serverUrl: string;
  token: string;
}

/**
 * Validate connect form input. A blank token field reuses the already saved token only when the
 * server URL matches the saved server; tokens are never echoed into the form.
 */
export function validateConnectInput(input: ConnectInput): ValidatedConnect {
  const serverUrl = normalizeServerUrl(input.serverUrl);
  const trimmedToken = String(input.token ?? "").trim();
  const reuseSaved =
    trimmedToken === "" &&
    typeof input.savedToken === "string" &&
    input.savedToken !== "" &&
    typeof input.savedServerUrl === "string" &&
    normalizeServerUrl(input.savedServerUrl) === serverUrl;
  const token = validatePat(trimmedToken || (reuseSaved ? input.savedToken : ""));
  return { serverUrl, token };
}

export function connectErrorMessage(error: unknown, language: Language = getLanguage()): string {
  if (error instanceof ConfigError) {
    if (error.code === "validation_failed") {
      return t("error.validationFailed", { message: redactSecrets(error.message) }, language);
    }
    return describeError({ code: error.code, message: error.message }, language);
  }
  if (error instanceof Error) return redactSecrets(error.message);
  return t("error.unknown", undefined, language);
}

export interface ProjectSelectOption {
  id: string;
  label: string;
  role: string | null;
  selected: boolean;
}

export function projectSelectOptions(
  config: ConnectionConfig,
  language: Language = getLanguage(),
): ProjectSelectOption[] {
  return config.projects.slice(0, 100).map((project: ProjectOption) => ({
    id: project.id,
    label: project.name,
    role: project.role,
    selected: project.id === config.project_id,
  }));
}

export function projectRoleLabel(
  project: ProjectOption | undefined,
  language: Language = getLanguage(),
): string {
  if (!project) return t("project.none", undefined, language);
  if (project.role) return t("project.role", { role: project.role }, language);
  return t("project.roleUnknown", undefined, language);
}

export interface TaskSelectOption {
  id: string;
  label: string;
  selected: boolean;
}

export function taskSelectOptions(
  tasks: readonly TaskSummary[],
  selectedTaskId: string | null,
): TaskSelectOption[] {
  return [
    { id: "", label: "", selected: !selectedTaskId },
    ...tasks.slice(0, 100).map((task) => ({
      id: task.id,
      label: task.title,
      selected: task.id === selectedTaskId,
    })),
  ];
}

export function shapeLabel(annotation: Annotation, language: Language = getLanguage()): string {
  switch (annotation.type) {
    case "rectangle":
      return t("annotation.rectangle", undefined, language);
    case "ellipse":
      return t("annotation.ellipse", undefined, language);
    case "arrow":
      return t("annotation.arrow", undefined, language);
    case "freehand":
      return t("annotation.freehand", undefined, language);
    case "pin":
      return t("annotation.pin", { number: annotation.number }, language);
  }
}

export function shapeBadge(annotation: Annotation): string {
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

export interface DraftBadgeModel {
  status: UploadStatus;
  label: string;
  className: string;
  tone: Tone;
  detail: string | null;
}

export function uploadStatusLabel(status: UploadStatus, language: Language = getLanguage()): string {
  const key = `upload.${status}` as MessageKey;
  return t(key, undefined, language);
}

/** Resolve the user-visible badge/tone for one draft combining draft + queue state. */
function uploadTone(status: UploadStatus): Tone {
  switch (status) {
    case "sent":
      return "ok";
    case "failed":
      return "error";
    case "queued":
    case "uploading":
    case "retry_wait":
      return "warn";
    default:
      return "neutral";
  }
}

export function draftBadgeModel(
  draft: CaptureDraft,
  queueItem: QueueItem | null,
  language: Language = getLanguage(),
): DraftBadgeModel {
  const status: UploadStatus = queueItem
    ? queueItem.status
    : draft.upload_state === "failed"
      ? "failed"
      : "local";
  const tone = uploadTone(status);
  const detail = queueItem?.last_error ?? draft.last_error ?? null;
  return {
    status,
    label: uploadStatusLabel(status, language),
    className: pillClass(tone),
    tone,
    detail,
  };
}

export function draftListItemLabel(
  draft: CaptureDraft,
  queueItem: QueueItem | null,
  language: Language = getLanguage(),
): string {
  const badge = draftBadgeModel(draft, queueItem, language).label;
  const title = draft.page_title || t("draft.untitled", undefined, language);
  return t("draft.listItem", { title, badge }, language);
}

export function draftMetaLabel(draft: CaptureDraft, language: Language = getLanguage()): string {
  const count = draft.annotations.length;
  return t(
    count === 1 ? "draft.meta" : "draft.metaMany",
    { width: draft.media.width, height: draft.media.height, count },
    language,
  );
}

export function draftCountLabel(count: number, max: number, language: Language = getLanguage()): string {
  return t(
    count === 1 ? "draft.count" : "draft.countMany",
    { count, max },
    language,
  );
}

export function queueSummaryModel(
  store: QueueStore,
  nowMs: number,
  language: Language = getLanguage(),
  allowed: (item: QueueItem) => boolean = () => true,
): { count: number; text: string; retryEnabled: boolean; nextRetryAt: number | null } {
  const items = store.items.filter(item => allowed(item) && !replayHold(item, nowMs));
  const count = items.length;
  const paused = store.items.length - count;
  const heldText = paused ? t("settings.queueHeld", { count: paused }, language) : "";
  if (count === 0) {
    return {
      count: 0,
      text: heldText || t("settings.queueEmpty", undefined, language),
      retryEnabled: false,
      nextRetryAt: null,
    };
  }
  // A backoff extending past expiry leaves only the manual retry option.
  const next = nextRetryAt({ ...store, items: items.filter(item =>
    item.next_retry_at !== null && item.next_retry_at < Date.parse(item.created_at) + REPLAY_WINDOW_MS) });
  const text = next === null || next <= nowMs
    ? t("settings.queueSummaryReady", { count }, language)
    : t("settings.queueSummary", { count, seconds: Math.ceil((next - nowMs) / 1000) }, language);
  return {
    count,
    text: heldText ? `${text} · ${heldText}` : text,
    retryEnabled: true,
    nextRetryAt: next,
  };
}

export interface BackoffPreview {
  attempts: number;
  delayMs: number;
  retryAt: number;
}

/** Deterministic preview of exponential retry/backoff (used by queue tests/UI copy). */
export function backoffPreview(attempts: number, nowMs: number, retryAfterMs?: number | null): BackoffPreview {
  const delayMs = computeBackoffMs(attempts, retryAfterMs);
  return { attempts, delayMs, retryAt: nowMs + delayMs };
}

export function receiptSummaryLines(
  receipt: UploadReceipt,
  language: Language = getLanguage(),
): { capture: string; round: string; task: string | null } {
  return {
    capture: `${t("receipt.captureId", undefined, language)}: ${receipt.capture_id}`,
    round: receipt.round_id
      ? `${t("receipt.roundId", undefined, language)}: ${receipt.round_id}`
      : "",
    task: receipt.task_title ? `${receipt.task_title} (${receipt.task_id ?? ""})` : null,
  };
}

export function suggestedTaskTitle(draft: Pick<CaptureDraft, "summary" | "page_title"> | null, language: Language = getLanguage()): string {
  if (!draft) return "";
  const title = (draft.summary.trim() || draft.page_title.trim()).replace(/[\r\n]+/g, " ");
  if (title) return [...title].slice(0, 200).join("");
  return t("receipt.taskTitlePlaceholder", undefined, language);
}

/** Display the same hold the worker would apply, without changing the saved queue. */
export function queueItemFor(store: QueueStore, draftId: string, nowMs = Date.now()): QueueItem | null {
  const item = queueItemForDraft(store, draftId);
  if (!item) return null;
  const hold = replayHold(item, nowMs);
  return hold ? { ...item, hold, status: "failed", next_retry_at: null } : item;
}

export function isQueueRetryable(status: number | undefined, code: string | undefined): boolean {
  if (code === "network_error" || code === "http_000") return true;
  return status === 429 || status === 503 || status === 502 || status === 504;
}
