import type { CaptureDraft } from "@atrium/annotations";
import { isRecord } from "./messages.ts";
import type { RecordingDraftLike } from "./recording-drafts.ts";

export type LocalDraft = CaptureDraft | RecordingDraftLike;

/** Sent only inside the extension. Compare under the storage lock: a second
 * panel can change the destination before a click reaches the worker. */
export function savedDestination(draft: LocalDraft) {
  return { kind: draft.kind, projectId: draft.project_id, taskId: draft.task_id };
}

export function matchesDestination(draft: LocalDraft, expected: unknown): boolean {
  return isRecord(expected) && expected.kind === draft.kind &&
    expected.projectId === draft.project_id && expected.taskId === draft.task_id;
}
