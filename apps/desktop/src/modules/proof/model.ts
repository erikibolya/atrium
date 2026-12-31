import {
  ACTOR_KINDS, ARTIFACT_KINDS, MAX_ANNOTATIONS_PER_CAPTURE, MAX_ROUND_ARTIFACTS,
  ROUND_KINDS, SHA256_PATTERN, UUID_V7_PATTERN, stableStringify, validateAnnotation,
  type Annotation,
} from "@atrium/annotations";
import type { VisualProofCompareView } from "@atrium/ui";
import { z } from "zod";
import { videoCapture } from "./video";

// Project the fields the comparison actually displays. In particular, do not pass through
// capture URLs, arbitrary server links, raw logs, or the capture's fallback media URL.
const id = z.string().regex(UUID_V7_PATTERN);
const revision = z.int().positive();
const note = z.string().max(8000); // 4000 Unicode code points may use two UTF-16 units each.
const artifactRef = z.object({
  artifact_id: id, kind: z.enum(ARTIFACT_KINDS), sha256: z.string().regex(SHA256_PATTERN),
});
const artifact = artifactRef.extend({
  available: z.boolean(), filename: z.string(), mime: z.string(), size_bytes: z.int().nonnegative(),
  width: revision.nullish(), height: revision.nullish(),
});
const artifacts = z.array(artifact).max(64);
const annotations = z.array(z.custom<Annotation>(value => validateAnnotation(value).ok))
  .max(MAX_ANNOTATIONS_PER_CAPTURE)
  .refine(items => new Set(items.map(item => item.id)).size === items.length);
const round = z.object({
  schema_version: z.literal(1), status: z.literal("submitted"),
  id, task_id: id, project_id: id, capture_id: id, kind: z.enum(ROUND_KINDS),
  run_id: id.nullish(), round_number: revision, previous_round_id: id.nullish(),
  created_at: z.string(), created_by: z.object({ kind: z.enum(ACTOR_KINDS), id: z.string() }),
  summary: note.nullish(), artifacts: z.array(artifactRef).max(MAX_ROUND_ARTIFACTS),
});
const historyItem = round.extend({
  annotations, artifact_details: artifacts, is_original: z.boolean(), is_latest_proof: z.boolean(),
});
const confirmation = z.object({
  round_id: id, task_id: id, project_id: id, actor_account_id: id,
  acknowledgement_only: z.literal(true), created_at: z.string(), note: note.nullish(),
});
const decision = z.object({
  id, run_id: id, task_id: id, verdict: z.enum(["approve", "reject", "request_changes"]),
});
const notes = z.array(note).max(32); // atrium-core DEFAULT_MAX_DIFF_NOTES
const compare = z.object({
  project_id: id, task_id: id, revision, generated_at: z.string(),
  task: z.object({
    id, project_id: id, title: z.string(), kind: z.string(), status: z.string(), priority: z.int(), revision,
  }),
  chain_valid: z.literal(true), proof_is_evidence_only: z.literal(true),
  requires_explicit_review_decision: z.literal(true), automerge_permitted: z.literal(false),
  has_original: z.boolean(), has_proof: z.boolean(), latest_proof_confirmed: z.boolean(),
  latest_proof_is_latest_round: z.boolean(), needs_confirmation: z.boolean(),
  original_round: round.nullish(), latest_proof_round: round.nullish(), rounds: z.array(historyItem).max(202),
  original_capture: z.union([videoCapture, z.object({ id, project_id: id })]).nullish(),
  original_artifacts: artifacts, proof_artifacts: artifacts,
  original_annotations: annotations, proof_annotations: annotations,
  annotation_diff: z.object({
    original_count: z.int().nonnegative(), proof_count: z.int().nonnegative(), truncated: z.boolean(),
    added_notes: notes, removed_notes: notes, persisting_notes: notes,
  }),
  latest_run: z.object({ id, project_id: id, task_id: id }).nullish(),
  verify: z.object({ passed: z.boolean(), exit_code: z.int().nullish(), timed_out: z.boolean().optional() }).nullish(),
  review: z.object({
    awaiting_human: z.boolean(), latest_decision: decision.nullish(),
    reviewer_verdict: z.enum(["approve", "reject"]).nullish(),
  }).nullish(),
  latest_review_decision: decision.nullish(), latest_confirmation: confirmation.nullish(),
  confirmations: z.array(confirmation).default([]), needs_attention: z.array(z.string()).max(32).default([]),
});

function check(ok: unknown): asserts ok {
  if (!ok) throw new Error("Inconsistent proof comparison");
}

function same(a: unknown, b: unknown) {
  return stableStringify(a ?? null) === stableStringify(b ?? null);
}

function checkHistory(rounds: z.infer<typeof historyItem>[], projectId: string, taskId: string) {
  const retained = new Set(rounds.map(item => item.id));
  check(retained.size === rounds.length);
  const files = new Map<string, z.infer<typeof artifact>>();
  const videoSources = new Map<string, string>();
  // The server retains the last 200 entries plus the original and latest proof, even if
  // either falls outside that window. Only the leading retained entries can have gaps.
  const tail = Math.max(0, rounds.length - 200);
  for (const [index, item] of rounds.entries()) {
    check(item.project_id === projectId && item.task_id === taskId);
    if (index < tail) check(item.is_original || item.is_latest_proof);
    check(item.kind !== "proof" || item.run_id);
    const previous = rounds[index - 1];
    check(item.round_number > (previous?.round_number ?? 0));
    if (item.round_number === (previous?.round_number ?? 0) + 1) {
      check((item.previous_round_id ?? undefined) === previous?.id);
    } else {
      check(rounds.length >= 200 && index <= tail && item.previous_round_id &&
        !retained.has(item.previous_round_id));
    }
    check(item.artifact_details.length === Math.min(item.artifacts.length, 64));
    for (const [n, file] of item.artifact_details.entries()) {
      const ref = item.artifacts[n]!;
      check(file.artifact_id === ref.artifact_id && file.kind === ref.kind && file.sha256 === ref.sha256);
      // Reusing a local blob across panes is safe only for one immutable file description.
      const known = files.get(file.artifact_id);
      check(!known || same(known, file));
      if (file.kind === "video") {
        // The resolver is keyed by artifact ID. A worker upload cannot inherit
        // another round's video URL even when the file descriptions are identical.
        check(!known || (item.kind !== "proof" && videoSources.get(file.artifact_id) === item.capture_id));
        if (item.kind !== "proof") videoSources.set(file.artifact_id, item.capture_id);
      }
      files.set(file.artifact_id, file);
    }
  }
}

/** Match both panes to the same task and immutable history before requesting any bytes. */
export function parseProof(input: unknown, expected: {
  projectId: string; taskId: string; taskKind: string; minimumRevision?: number;
}): VisualProofCompareView {
  const { projectId, taskId, taskKind, minimumRevision = 1 } = expected;
  const view = compare.parse(input);
  check(view.project_id === projectId && view.task_id === taskId && view.task.project_id === projectId &&
    view.task.id === taskId && view.task.kind === taskKind && view.task.revision === view.revision &&
    view.revision >= minimumRevision);
  const { rounds, latest_run: run, verify, review, latest_confirmation: receipt } = view;
  checkHistory(rounds, projectId, taskId);
  const first = rounds.find(row => row.kind === "intake");
  const last = rounds.filter(row => row.kind === "proof").at(-1);
  check(view.has_original === Boolean(first) && view.has_proof === Boolean(last));
  check(rounds.every(row => row.is_original === (row === first) && row.is_latest_proof === (row === last)));
  check(same(view.original_round, first && round.parse(first)) && same(view.latest_proof_round, last && round.parse(last)));
  check(same(view.original_artifacts, first?.artifact_details ?? []) &&
    same(view.proof_artifacts, last?.artifact_details ?? []) &&
    same(view.original_annotations, first?.annotations ?? []) && same(view.proof_annotations, last?.annotations ?? []));
  check(view.annotation_diff.original_count === view.original_annotations.length &&
    view.annotation_diff.proof_count === view.proof_annotations.length);
  // A capture can be reused by an intake on a different task. Its task_id is not the
  // authority for this link; the submitted intake round above is.
  if (view.original_capture) check(view.original_capture.project_id === projectId && view.original_capture.id === first?.capture_id);
  check(view.latest_proof_is_latest_round === (last !== undefined && last === rounds.at(-1)));
  check(view.latest_proof_confirmed === Boolean(receipt) && same(receipt, view.confirmations.at(-1)));
  check(view.needs_confirmation === (view.latest_proof_is_latest_round && !receipt));
  for (const item of view.confirmations) {
    check(item.project_id === projectId && item.task_id === taskId && item.round_id === last?.id);
  }
  if (run) check(run.project_id === projectId && run.task_id === taskId);
  if (verify) check(run && verify.passed === (verify.exit_code === 0 && !verify.timed_out));
  if (review) check(run);
  check(same(view.latest_review_decision, review?.latest_decision));
  if (view.latest_review_decision) {
    check(view.latest_review_decision.run_id === run?.id && view.latest_review_decision.task_id === taskId);
  }
  return view;
}
