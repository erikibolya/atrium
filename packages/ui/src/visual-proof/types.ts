/**
 * TypeScript types mirroring the additive P5-06 proof contracts
 * (`atrium-contracts::proof` + flattened `visual::RoundView`).
 *
 * These types are presentation-only: the server remains the authority for validation,
 * authorisation, artifact access checks and review/merge gates.
 */

/** Supported UI locales. */
export type VisualProofLocale = "en" | "cs";

/** Canonical round kinds. */
export type VisualProofRoundKind = "intake" | "proof" | "revision";

/** Canonical round artifact kinds. */
export type VisualProofArtifactKind =
  | "annotated_png"
  | "screenshot"
  | "video"
  | "contact_sheet"
  | "trace"
  | "manifest";

/** Actor descriptor (server-persisted). */
export interface VisualProofActor {
  kind: "user" | "agent" | "worker" | "system";
  id: string;
}

/** Normalized point in [0, 1]. */
export interface VisualProofPoint {
  x: number;
  y: number;
}

/** Annotation style; `stroke_width` is a fraction of the natural media minimum dimension. */
export interface VisualProofAnnotationStyle {
  color: string;
  stroke_width: number;
  opacity: number;
}

/** Video annotation timecode (marker `at_ms` or range `start_ms`/`end_ms`). */
export interface VisualProofAnnotationTime {
  at_ms?: number;
  start_ms?: number;
  end_ms?: number;
}

/** Normalized visual annotation (plain-text note only; never HTML). */
export interface VisualProofAnnotation {
  id: string;
  type: "rectangle" | "ellipse" | "arrow" | "freehand" | "pin";
  x?: number;
  y?: number;
  width?: number;
  height?: number;
  number?: number;
  from?: VisualProofPoint;
  to?: VisualProofPoint;
  points?: VisualProofPoint[];
  closed?: boolean;
  style: VisualProofAnnotationStyle;
  time?: VisualProofAnnotationTime | null;
  note?: string | null;
  author?: VisualProofActor | null;
  created_at?: string | null;
}

/** Round artifact reference stored in the canonical round document. */
export interface VisualProofRoundArtifactRef {
  kind: VisualProofArtifactKind;
  artifact_id: string;
  sha256: string;
}

/** Resolved artifact metadata view (artifact IDs only; downloads use access-checked URLs). */
export interface VisualProofArtifactView {
  kind: VisualProofArtifactKind;
  artifact_id: string;
  sha256: string;
  filename: string;
  mime: string;
  size_bytes: number;
  width?: number | null;
  height?: number | null;
  available: boolean;
}

/** Round view with round-scoped proof annotations and resolved artifact metadata. */
export interface VisualProofRoundView {
  schema_version?: number;
  id: string;
  project_id: string;
  task_id?: string | null;
  run_id?: string | null;
  capture_id: string;
  kind: VisualProofRoundKind;
  round_number: number;
  previous_round_id?: string | null;
  created_at: string;
  created_by: VisualProofActor;
  summary?: string | null;
  artifacts: VisualProofRoundArtifactRef[];
  status?: string;
  source_client?: string | null;
  submitted_at?: string | null;
  annotations?: VisualProofAnnotation[];
  artifact_details?: VisualProofArtifactView[];
  is_original?: boolean;
  is_latest_proof?: boolean;
}

/** Human visual acknowledgement (never a merge approval). */
export interface VisualProofConfirmationView {
  round_id: string;
  task_id: string;
  project_id: string;
  actor_account_id: string;
  note?: string | null;
  acknowledgement_only: boolean;
  created_at: string;
}

/** Annotation note/count diff between original intake and latest proof. */
export interface ProofAnnotationDiffView {
  original_count: number;
  proof_count: number;
  added_notes: string[];
  removed_notes: string[];
  persisting_notes: string[];
  truncated: boolean;
}

/** Task context embedded in the compare view. */
export interface VisualProofTaskView {
  id: string;
  project_id: string;
  title: string;
  kind: string;
  status: string;
  priority: number;
  role_key?: string | null;
  revision: number;
  needs_attention_reason?: string | null;
}

/** Original capture lite view (annotations live on the top-level compare fields). */
export interface VisualProofCaptureView {
  id?: string;
  media?: { artifact_id?: string; mime?: string };
  trace_artifact_id?: string | null;
  annotations?: VisualProofAnnotation[];
  summary?: string | null;
}

/** Verify summary of the latest run. */
export interface VisualProofVerifyView {
  command?: string | null;
  exit_code?: number | null;
  output?: string | null;
  passed?: boolean;
  timed_out?: boolean;
  duration_ms?: number | null;
}

/** Latest review summary of the task/run. */
export interface VisualProofReviewView {
  awaiting_human?: boolean;
  latest_decision?: VisualProofReviewDecisionView | null;
  reviewer_verdict?: string | null;
  reviewer_findings?: Array<{ message?: string; severity?: string; file?: string; line?: number }>;
  reviewer_feedback?: string | null;
  feedback_signature?: string | null;
}

/** Review decision lite view. */
export interface VisualProofReviewDecisionView {
  id?: string;
  source?: string;
  actor_account_id?: string | null;
  verdict?: string;
  feedback?: string | null;
  created_at?: string;
}

/** Full proof comparison read model (`GET /api/v1/tasks/{task_id}/visual-proof`). */
export interface VisualProofCompareView {
  project_id: string;
  task_id: string;
  task: VisualProofTaskView;
  original_round?: VisualProofRoundView | null;
  latest_proof_round?: VisualProofRoundView | null;
  rounds?: VisualProofRoundView[];
  original_capture?: VisualProofCaptureView | null;
  original_annotations?: VisualProofAnnotation[];
  proof_annotations?: VisualProofAnnotation[];
  annotation_diff: ProofAnnotationDiffView;
  original_artifacts?: VisualProofArtifactView[];
  proof_artifacts?: VisualProofArtifactView[];
  confirmations?: VisualProofConfirmationView[];
  latest_confirmation?: VisualProofConfirmationView | null;
  latest_run?: { id?: string; status?: string; attempt_number?: number } | null;
  verify?: VisualProofVerifyView | null;
  review?: VisualProofReviewView | null;
  latest_review_decision?: VisualProofReviewDecisionView | null;
  needs_attention?: string[];
  chain_valid: boolean;
  latest_proof_is_latest_round: boolean;
  latest_proof_confirmed: boolean;
  needs_confirmation: boolean;
  has_original: boolean;
  has_proof: boolean;
  proof_is_evidence_only: boolean;
  requires_explicit_review_decision: boolean;
  automerge_permitted: boolean;
  revision: number;
  generated_at: string;
}

/** Project visual-proof overview (`GET /api/v1/projects/{project_id}/visual-proof`). */
export interface VisualProofProjectView {
  project_id: string;
  generated_at: string;
  total: number;
  truncated: boolean;
  items: Array<{
    task_id: string;
    title: string;
    kind: string;
    status: string;
    latest_round_id?: string | null;
    latest_round_kind?: VisualProofRoundKind | null;
    latest_round_number?: number | null;
    original_round_id?: string | null;
    latest_proof_round_id?: string | null;
    latest_proof_is_latest_round: boolean;
    latest_proof_confirmed: boolean;
    needs_confirmation: boolean;
    original_annotation_count: number;
    proof_annotation_count: number;
    proof_artifact_count: number;
    needs_attention?: string[];
    chain_valid: boolean;
    proof_is_evidence_only: boolean;
    requires_explicit_review_decision: boolean;
    automerge_permitted: boolean;
  }>;
}
