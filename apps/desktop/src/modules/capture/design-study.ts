/**
 * Capture → Studio design-study helpers. Captures create a decoupled design study through the
 * auto-start generation API (never a backing `DesignStudy` task) and deep-link to the Studio
 * study detail for human variant review/approval.
 */
import { annotationTimeSpan, formatTimecode, isUuidV7 } from "@atrium/annotations";
import { designStudyDeepLink } from "../../lib/deep-links";
import { DESIGN_STUDY_STATES, type StudioApi } from "../studio/types";
import { CaptureApiError } from "./errors";
import { redactText } from "./redaction";
import type { CaptureCreateDesignStudyRequest, CaptureDesignStudyResult, DesktopCaptureDraft } from "./types";

export const MAX_DESIGN_STUDY_TITLE_LENGTH = 200;

/** Replays return the current study, which may have changed since the first POST. */
export function validCaptureStudy(study: CaptureDesignStudyResult, projectId: string): boolean {
  return study?.project_id === projectId && isUuidV7(study.study_id) &&
    typeof study.title === "string" && study.title.trim().length > 0 &&
    [...study.title].length <= MAX_DESIGN_STUDY_TITLE_LENGTH &&
    DESIGN_STUDY_STATES.some(state => state === study.state) &&
    (study.revision === undefined || (Number.isSafeInteger(study.revision) && study.revision > 0));
}

/** Only screenshot receipts are sources. Video notes are already in the text brief. */
export async function createCaptureDesignStudy(
  studio: Pick<StudioApi, "createStudy">,
  request: CaptureCreateDesignStudyRequest,
): Promise<CaptureDesignStudyResult> {
  if (request.kind === "screenshot" && !request.round_id) {
    throw new CaptureApiError({ code: "validation_failed", message: "Missing screenshot round." });
  }
  const { study, revision } = await studio.createStudy(request.project_id, {
    title: request.title,
    brief: request.brief,
    source_capture: request.kind === "screenshot" && request.round_id
      ? { capture_id: request.capture_id, round_id: request.round_id }
      : undefined,
  }, request.idempotency_key);
  return {
    project_id: study.project_id,
    study_id: study.id,
    title: study.title,
    state: study.state,
    status: study.status,
    revision,
    generation_started: study.state === "generating" || Boolean(study.generation_job_id),
    deep_link: captureDesignStudyDeepLink(request.project_id, study.id),
  };
}

function cleanText(value: string, max: number): string {
  return [...redactText(value).replace(/\s+/g, " ").trim()].slice(0, max).join("");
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
  return [...lines.join("\n").trim()].slice(0, 16000).join("");
}

/** Canonical Studio study deep link for a capture-created study. */
export function captureDesignStudyDeepLink(projectId: string, studyId: string): string {
  return designStudyDeepLink({ projectId, studyId });
}
