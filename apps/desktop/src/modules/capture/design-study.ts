/**
 * Capture → Studio design-study helpers. Captures create a decoupled design study through the
 * auto-start generation API (never a backing `DesignStudy` task) and deep-link to the Studio
 * study detail for human variant review/approval.
 */
import { annotationTimeSpan, formatTimecode } from "@atrium/annotations";
import { designStudyDeepLink } from "../../lib/deep-links";
import { redactText } from "./redaction";
import type { DesktopCaptureDraft } from "./types";

export const MAX_DESIGN_STUDY_TITLE_LENGTH = 200;

function cleanText(value: string, max: number): string {
  return redactText(value).replace(/\s+/g, " ").trim().slice(0, max);
}

/** Derives a safe default study title from the captured page title/draft. */
export function defaultCaptureDesignStudyTitle(
  draft: Pick<DesktopCaptureDraft, "page_title" | "summary" | "capture_source_name"> | null | undefined,
): string {
  if (!draft) return "";
  const pageTitle = cleanText(draft.page_title ?? "", MAX_DESIGN_STUDY_TITLE_LENGTH);
  // Native screenshots use the display name for both fields. Prefer the author’s summary
  // over a generic display label, but retain page titles from browser captures.
  if (pageTitle && draft.page_title !== draft.capture_source_name) return pageTitle;
  const summary = cleanText(draft.summary ?? "", MAX_DESIGN_STUDY_TITLE_LENGTH);
  return summary || pageTitle;
}

/** Only text for generation. A capture's source URL is private upload metadata. */
export function buildCaptureDesignStudyBrief(
  draft: Pick<DesktopCaptureDraft, "summary" | "page_title" | "annotations"> | null,
  fallbackSummary = "",
): string {
  if (!draft) return cleanText(fallbackSummary, 16000);
  const lines: string[] = [];
  const summary = redactText((draft.summary || fallbackSummary || "").trim());
  if (summary) {
    lines.push(summary);
  }
  if (draft.page_title?.trim()) {
    lines.push("", `Page title: ${redactText(draft.page_title.trim())}`);
  } else if (!summary) {
    lines.push("Create design variants from this captured screen.");
  }
  const notes = new Set<string>();
  for (const annotation of draft.annotations) {
    const note = redactText((annotation.note ?? "").trim());
    if (!note) continue;
    const span = annotationTimeSpan(annotation);
    const time = span && (span.startMs === span.endMs
      ? formatTimecode(span.startMs)
      : `${formatTimecode(span.startMs)} – ${formatTimecode(span.endMs)}`);
    notes.add(time ? `- ${time}: ${note}` : `- ${note}`);
  }
  if (notes.size > 0) {
    lines.push("", "Annotated feedback:", ...notes);
  }
  return lines.join("\n").trim().slice(0, 16000);
}

/** Canonical Studio study deep link for a capture-created study. */
export function captureDesignStudyDeepLink(projectId: string, studyId: string): string {
  return designStudyDeepLink({ projectId, studyId });
}
