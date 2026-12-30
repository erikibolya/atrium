/**
 * Pure view-model helpers for the P5-04 recording/trace side-panel UI (DOM-free, unit-tested).
 */
import { formatTimecode, type Annotation } from "@atrium/annotations";
import { describeError, getLanguage, t, type Language } from "../lib/i18n.ts";
import type { QueueItem, UploadStatus } from "../lib/offline.ts";
import { recordingItemToUploadMetadata } from "../lib/recording-drafts.ts";
import type {
  RecordingDraft,
  RecordingDraftLike,
  RecordingStatus,
  RecordingState,
} from "../lib/recording-drafts.ts";
import { pillClass, type Tone } from "../lib/sidepanel-model.ts";
import { redactSecrets } from "../lib/redaction.ts";
import { markerLabel, timelineMarkerLayouts, timelineWindow, type TimelineView } from "../overlay/timeline.ts";

export function recordingStateLabel(state: RecordingState, language: Language = getLanguage()): string {
  return t(`record.state.${state}` as const, undefined, language);
}

export function recordingStateTone(state: RecordingState): Tone {
  switch (state) {
    case "recording":
      return "warn";
    case "processing":
      return "info";
    case "ready":
      return "ok";
    case "error":
      return "error";
    default:
      return "neutral";
  }
}

export function recordingStateBadge(
  state: RecordingState,
  language: Language = getLanguage(),
): { text: string; className: string; tone: Tone } {
  const tone = recordingStateTone(state);
  return {
    text: recordingStateLabel(state, language),
    className: pillClass(tone),
    tone,
  };
}

export function formatRecordingDuration(ms: number): string {
  const safe = Number.isFinite(ms) && ms > 0 ? Math.min(ms, 86_400_000) : 0;
  return formatTimecode(Math.round(safe));
}

export interface RecordingStatusModel {
  state: RecordingState;
  label: string;
  className: string;
  tone: Tone;
  indicatorVisible: boolean;
  indicatorText: string;
  detail: string;
  debuggerBannerVisible: boolean;
  canStart: boolean;
  canStop: boolean;
  canCancel: boolean;
  canTraceStart: boolean;
  traceActive: boolean;
  warnings: string[];
}

export function recordingStatusModel(
  status: RecordingStatus,
  language: Language = getLanguage(),
): RecordingStatusModel {
  const badge = recordingStateBadge(status.state, language);
  const duration = formatRecordingDuration(status.elapsed_ms);
  let indicatorText = "";
  if (status.state === "recording") {
    indicatorText =
      status.kind === "trace"
        ? t("record.indicatorTrace", { time: duration }, language)
        : t("record.indicatorRecording", { time: duration }, language);
  } else if (status.state === "processing") {
    indicatorText = t("record.indicatorProcessing", undefined, language);
  } else if (status.state === "ready") {
    indicatorText = t("record.indicatorReady", undefined, language);
  }
  let detail = "";
  if (status.error) {
    detail = describeError(
      { code: status.error.code, message: status.error.message },
      language,
    );
  } else if (status.state === "recording") {
    detail = status.kind === "trace" ? t("record.traceStarted", undefined, language) : t("record.recordingStarted", undefined, language);
  } else if (status.state === "processing") {
    detail = t("record.indicatorProcessing", undefined, language);
  } else if (status.state === "ready") {
    detail = t("record.savedLocally", undefined, language);
  }
  const active = status.state === "recording" || status.state === "processing";
  return {
    state: status.state,
    label: badge.text,
    className: badge.className,
    tone: badge.tone,
    indicatorVisible: status.state === "recording" || status.state === "processing",
    indicatorText,
    detail,
    debuggerBannerVisible: status.debugger_active && status.state === "recording",
    canStart: !active,
    canStop: status.state === "recording",
    canCancel: active,
    canTraceStart: !active,
    traceActive: status.state === "recording" && status.kind === "trace",
    warnings: status.warnings.map(entry => {
      if (entry.startsWith("duration_warning:")) return status.state === "recording" ? t("record.nearDuration", undefined, language) : "";
      if (entry.startsWith("size_warning:")) return status.state === "recording" ? t("record.nearSize", undefined, language) : "";
      if (entry.startsWith("cap_reached:Duration")) return t("record.durationReached", undefined, language);
      if (entry.startsWith("cap_reached:Size")) return t("record.sizeReached", undefined, language);
      if (entry.startsWith("debugger_detached:")) return t("record.traceDetached", undefined, language);
      if (entry === "service_worker_recovered") return t("record.workerRecovered", undefined, language);
      if (entry === "session_cleanup_failed") return t("record.cleanupFailed", undefined, language);
      if (entry === "recording_timeline_estimated") return t("record.timelineEstimated", undefined, language);
      const difference = /^recording_timeline_difference:([1-9]\d{0,6})$/.exec(entry);
      if (difference) return t("record.timelineDifference", {
        elapsed: duration, end: formatRecordingDuration(Number(difference[1])),
      }, language);
      return redactSecrets(entry);
    }).filter(Boolean),
  };
}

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

export interface RecordingBadgeModel {
  status: UploadStatus;
  label: string;
  className: string;
  tone: Tone;
  detail: string | null;
}

export function recordingBadgeModel(
  item: RecordingDraftLike,
  queueItem: QueueItem | null,
  language: Language = getLanguage(),
): RecordingBadgeModel {
  const status: UploadStatus = queueItem
    ? queueItem.status
    : item.upload_state === "failed"
      ? "failed"
      : "local";
  const tone = uploadTone(status);
  const key =
    status === "failed"
      ? "upload.failed"
      : status === "queued"
        ? "upload.queued"
        : status === "retry_wait"
          ? "upload.retry_wait"
          : "upload.local";
  return {
    status,
    label: t(key, undefined, language),
    className: pillClass(tone),
    tone,
    detail: queueItem?.last_error ?? item.last_error ?? null,
  };
}

export function recordingKindLabel(item: RecordingDraftLike, language: Language = getLanguage()): string {
  return item.kind === "video" ? t("record.draftVideo", undefined, language) : t("record.draftTrace", undefined, language);
}

export function recordingListLabel(
  item: RecordingDraftLike,
  badge: string,
  language: Language = getLanguage(),
): string {
  const title = item.page_title || t("draft.untitled", undefined, language);
  return `${recordingKindLabel(item, language)} · ${title} · ${badge}`;
}

export function recordingMetaLabel(item: RecordingDraftLike, language: Language = getLanguage()): string {
  if (item.kind === "video") {
    const time = formatRecordingDuration(item.media.duration_ms);
    return t(
      "record.metaVideo",
      {
        width: item.media.width,
        height: item.media.height,
        duration: item.timeline_estimated ? t("record.estimatedDuration", { time }, language) : time,
        count: item.annotations.length,
      },
      language,
    );
  }
  return t(
    "record.metaTrace",
    {
      console: item.trace.console.length,
      network: item.trace.network.length,
      actions: item.trace.actions.length,
    },
    language,
  );
}

export function recordingDetailTitle(item: RecordingDraftLike, language: Language = getLanguage()): string {
  const title = item.page_title || t("draft.untitled", undefined, language);
  return `${recordingKindLabel(item, language)} · ${title}`;
}

export function annotationTimeLabel(annotation: Annotation, language: Language = getLanguage()): string {
  if (!annotation.time) return "";
  if ("at_ms" in annotation.time) {
    return t("record.annotationTimeMarker", { time: formatTimecode(annotation.time.at_ms) }, language);
  }
  return t(
    "record.annotationTimeRange",
    {
      start: formatTimecode(annotation.time.start_ms),
      end: formatTimecode(annotation.time.end_ms),
    },
    language,
  );
}

/** Render just the requested entries, including when a page spans two sections.
 * Escape line breaks and directional overrides so one message cannot impersonate
 * another entry. This changes presentation only, never the saved trace. */
export function tracePreviewLines(draft: RecordingDraftLike, maxLines = 8, offset = 0): string[] {
  const trace = draft.trace;
  if (!trace) return [];
  const lines: string[] = [];
  const text = (value: string) => value.replace(/[\u0000-\u001f\u007f-\u009f\u2028-\u202e\u2066-\u2069]/g,
    char => `\\u${char.charCodeAt(0).toString(16).padStart(4, "0")}`);
  for (const entry of trace.network.slice(offset, offset + maxLines)) {
    const status = entry.status !== undefined ? ` (${entry.status})` : "";
    const timing = entry.duration_ms !== undefined ? ` · ${entry.duration_ms} ms` : "";
    lines.push(`${entry.method} ${text(entry.url)}${status}${timing}`);
  }
  offset = Math.max(0, offset - trace.network.length);
  for (const entry of trace.console.slice(offset, offset + maxLines - lines.length)) {
    lines.push(`[${entry.level}] ${text(entry.message)} · ${entry.timestamp_ms} ms`);
  }
  offset = Math.max(0, offset - trace.console.length);
  for (const entry of trace.actions.slice(offset, offset + maxLines - lines.length)) {
    lines.push(`${entry.kind}${entry.target ? ` ${text(entry.target)}` : ""} · ${entry.timestamp_ms} ms`);
  }
  return lines;
}

export interface TimelineRenderMarker {
  id: string;
  annotation: Annotation;
  className: string;
  leftPercent: number;
  widthPercent: number;
  label: string;
  title: string;
  visible: boolean;
}

export function timelineRenderModel(
  draft: RecordingDraft,
  view: TimelineView,
): { window: ReturnType<typeof timelineWindow>; markers: TimelineRenderMarker[] } {
  const window = timelineWindow(draft.media.duration_ms, view);
  const markers = timelineMarkerLayouts(draft.annotations, draft.media.duration_ms, view).map((layout) => ({
    id: layout.id,
    annotation: layout.annotation,
    className: `timeline-marker timeline-marker--${layout.kind}${layout.visible ? "" : " is-outside"}`,
    leftPercent: layout.leftPercent,
    widthPercent: layout.widthPercent,
    label: layout.kind === "marker" ? "●" : "▬",
    title: `${markerLabel(layout.annotation)}${layout.annotation.note ? ` — ${layout.annotation.note}` : ""}`,
    visible: layout.visible,
  }));
  return { window, markers };
}

export function validateRecordingForUpload(draft: RecordingDraftLike): string | null {
  try {
    recordingItemToUploadMetadata(draft);
    return null;
  } catch (error) {
    return error instanceof Error ? error.message : String(error);
  }
}

/** Suggested heading/status when nothing is selected. */
export function recordingEmptyLabel(language: Language = getLanguage()): string {
  return t("record.listEmpty", undefined, language);
}
