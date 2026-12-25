export type WindowKey = "rolling" | "weekly" | "monthly";
export type Edge = "before" | "after";
export type Status =
  "available" | "unsupported_provider" | "unsupported_version" | "unavailable" | "timeout" | "interrupted";
export interface Reading {
  window: WindowKey;
  used_bp: number;
  step_bp: number;
  observed_ms: number;
  reset_ms: number | null;
}
export interface Manual {
  run_id: string;
  edge: Edge;
  reading: Reading;
}
interface Boundary {
  at_ms: number;
  status: Status;
  readings: Reading[];
}
interface Phase {
  run_id: string;
  task_id: string;
  model: string | null;
  role: "orchestration" | "review";
  before: Boundary | null;
  after: Boundary | null;
}
interface Summary {
  pool: "shared" | "go";
  window: WindowKey;
  used_bp: number | null;
  observed_ms: number;
  reset_ms: number | null;
  automatic: boolean;
  orchestration_bp: number | null;
  review_bp: number | null;
  typical_bp: number | null;
  samples: number;
  excluded: number;
  resets: number;
}
export interface QuotaView {
  windows: Summary[];
  phases: Phase[];
}
