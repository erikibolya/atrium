/**
 * Shared authoritative activity rail projection.
 *
 * The shell feeds this module only server snapshots/events and persisted local signals:
 * - Hub: project-scoped needs-attention projection (and optional active runs).
 * - Design: `GET /api/v1/projects/{project_id}/design/activity` reconciled from SSE design events.
 * - Capture: local desktop drafts owned by the active project (queued/failed upload states).
 * Brief and Ops only render a badge when a real signal is supplied; they never invent state.
 */

import type { DesktopCaptureDraft } from "../../modules/capture/types";

import type {
  DesignStudioActivityCounts,
  DesignStudioActivityView,
  DesignStudyActivityView,
} from "../../modules/studio/types";

type CaptureActivity = Pick<DesktopCaptureDraft, "project_id" | "upload_state">;

export type ActivityModuleId = "hub" | "design" | "capture" | "brief" | "ops";

export type ActivityBadgeTone =
  | "attention"
  | "brand"
  | "info"
  | "danger"
  | "success"
  | "neutral";

export type ActivitySignalKind =
  | "hub_attention"
  | "hub_active_runs"
  | "design_failed"
  | "design_variants_ready"
  | "design_awaiting_decision"
  | "design_rendering"
  | "design_generating"
  | "capture_failed"
  | "capture_queued";

export interface ActivitySignal {
  kind: ActivitySignalKind;
  count: number;
  tone: ActivityBadgeTone;
  status: string;
  /** Render a status dot rather than a count for active work indicators. */
  dot?: boolean;
}

export interface ModuleActivityBadge {
  moduleId: ActivityModuleId;
  tone: ActivityBadgeTone;
  count: number;
  dot: boolean;
  status: string;
  primary: ActivitySignal;
  signals: ActivitySignal[];
}

export interface ActivityProjectionInput {
  projectId: string | null;
  hubNeedsAttention?: number;
  hubActiveRuns?: number;
  designActivity?: DesignStudioActivityView | null;
  captureDrafts?: readonly CaptureActivity[] | null;
}

export interface ActivityProjection {
  projectId: string | null;
  badges: Partial<Record<ActivityModuleId, ModuleActivityBadge>>;
}

const EMPTY_COUNTS: DesignStudioActivityCounts = {
  total: 0,
  brief_ready: 0,
  generating: 0,
  rendering: 0,
  awaiting_decision: 0,
  approved: 0,
  rejected: 0,
  failed: 0,
  new_variants_ready: 0,
};

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function nonNegativeCount(value: unknown): number {
  return typeof value === "number" && Number.isFinite(value)
    ? Math.max(0, Math.trunc(value))
    : 0;
}

function normalizeActivityStudy(raw: unknown): DesignStudyActivityView | null {
  if (!isRecord(raw)) return null;
  if (typeof raw.study_id !== "string" || raw.study_id.length === 0) return null;
  if (typeof raw.title !== "string") return null;
  if (typeof raw.status !== "string" || typeof raw.state !== "string") return null;
  if (typeof raw.revision !== "number" || typeof raw.updated_at !== "string") return null;
  return {
    study_id: raw.study_id,
    title: raw.title,
    status: raw.status as DesignStudyActivityView["status"],
    state: raw.state as DesignStudyActivityView["state"],
    revision: Math.max(0, Math.trunc(raw.revision)),
    updated_at: raw.updated_at,
    ...(typeof raw.active_round_id === "string" ? { active_round_id: raw.active_round_id } : {}),
    ...(typeof raw.latest_job_id === "string" ? { latest_job_id: raw.latest_job_id } : {}),
    ...(typeof raw.latest_job_state === "string"
      ? { latest_job_state: raw.latest_job_state as DesignStudyActivityView["latest_job_state"] }
      : {}),
    ...(typeof raw.failure_code === "string" ? { failure_code: raw.failure_code } : {}),
    ...(typeof raw.failure_class === "string" ? { failure_class: raw.failure_class } : {}),
    retryable: raw.retryable === true,
    generating: raw.generating === true,
    rendering: raw.rendering === true,
    awaiting_decision: raw.awaiting_decision === true,
    failed: raw.failed === true,
    variant_count: nonNegativeCount(raw.variant_count),
    new_variants_ready: nonNegativeCount(raw.new_variants_ready),
    pending_variants: nonNegativeCount(raw.pending_variants),
    approved_variants: nonNegativeCount(raw.approved_variants),
    rejected_variants: nonNegativeCount(raw.rejected_variants),
  };
}

/**
 * Tolerant normalizer for `GET /api/v1/projects/{project_id}/design/activity`.
 * Missing/malformed counts become zero rather than invented values.
 */
export function normalizeDesignActivity(
  raw: unknown,
  fallbackProjectId: string,
): DesignStudioActivityView | null {
  const record = raw;
  if (!isRecord(record)) return null;
  const countsRaw = isRecord(record.counts) ? record.counts : {};
  const counts: DesignStudioActivityCounts = {
    total: nonNegativeCount(countsRaw.total),
    brief_ready: nonNegativeCount(countsRaw.brief_ready),
    generating: nonNegativeCount(countsRaw.generating),
    rendering: nonNegativeCount(countsRaw.rendering),
    awaiting_decision: nonNegativeCount(countsRaw.awaiting_decision),
    approved: nonNegativeCount(countsRaw.approved),
    rejected: nonNegativeCount(countsRaw.rejected),
    failed: nonNegativeCount(countsRaw.failed),
    new_variants_ready: nonNegativeCount(countsRaw.new_variants_ready),
  };
  const studies = Array.isArray(record.studies)
    ? record.studies
        .map(normalizeActivityStudy)
        .filter((study): study is DesignStudyActivityView => study !== null)
    : [];
  return {
    project_id:
      typeof record.project_id === "string" && record.project_id.length > 0
        ? record.project_id
        : fallbackProjectId,
    generated_at:
      typeof record.generated_at === "string" && record.generated_at.length > 0
        ? record.generated_at
        : "",
    counts,
    studies,
  };
}

function makeBadge(
  moduleId: ActivityModuleId,
  signals: readonly ActivitySignal[],
): ModuleActivityBadge | undefined {
  const primary = signals[0];
  if (!primary) return undefined;
  return {
    moduleId,
    tone: primary.tone,
    count: primary.count,
    dot: primary.dot === true,
    status: primary.status,
    primary,
    signals: [...signals],
  };
}

function deriveHubBadge(input: ActivityProjectionInput): ModuleActivityBadge | undefined {
  const signals: ActivitySignal[] = [];
  const attention = nonNegativeCount(input.hubNeedsAttention ?? 0);
  if (attention > 0) {
    signals.push({
      kind: "hub_attention",
      count: attention,
      tone: "attention",
      status: "attention",
    });
  }
  const activeRuns = nonNegativeCount(input.hubActiveRuns ?? 0);
  if (activeRuns > 0) {
    signals.push({
      kind: "hub_active_runs",
      count: activeRuns,
      tone: "info",
      status: "active",
    });
  }
  return makeBadge("hub", signals);
}

function deriveDesignBadge(
  activity: DesignStudioActivityView | null | undefined,
  projectId: string,
): ModuleActivityBadge | undefined {
  if (!activity || activity.project_id !== projectId) return undefined;
  const counts = activity.counts ?? EMPTY_COUNTS;
  const signals: ActivitySignal[] = [];
  if (counts.failed > 0) {
    signals.push({
      kind: "design_failed",
      count: counts.failed,
      tone: "danger",
      status: "failed",
    });
  }
  if (counts.new_variants_ready > 0) {
    signals.push({
      kind: "design_variants_ready",
      count: counts.new_variants_ready,
      tone: "brand",
      status: "ready",
    });
  }
  if (counts.awaiting_decision > 0) {
    signals.push({
      kind: "design_awaiting_decision",
      count: counts.awaiting_decision,
      tone: "attention",
      status: "awaiting_decision",
    });
  }
  if (counts.generating > 0) {
    signals.push({
      kind: "design_generating",
      count: counts.generating,
      tone: "info",
      status: "generating",
      dot: true,
    });
  } else if (counts.rendering > 0) {
    signals.push({
      kind: "design_rendering",
      count: counts.rendering,
      tone: "info",
      status: "rendering",
      dot: true,
    });
  }
  return makeBadge("design", signals);
}

function deriveCaptureBadge(
  drafts: readonly CaptureActivity[] | null | undefined,
  projectId: string,
): ModuleActivityBadge | undefined {
  const projectDrafts = (drafts ?? []).filter((draft) => draft.project_id === projectId);
  const failed = projectDrafts.filter((draft) => draft.upload_state === "failed").length;
  const queued = projectDrafts.filter((draft) => draft.upload_state === "queued").length;
  const signals: ActivitySignal[] = [];
  if (failed > 0) {
    signals.push({
      kind: "capture_failed",
      count: failed,
      tone: "danger",
      status: "failed",
    });
  }
  if (queued > 0) {
    signals.push({
      kind: "capture_queued",
      count: queued,
      tone: "info",
      status: "queued",
    });
  }
  return makeBadge("capture", signals);
}

/** Derives project-scoped badges from authoritative snapshots; inactive modules are omitted. */
export function deriveActivityBadges(input: ActivityProjectionInput): ActivityProjection {
  const projectId = input.projectId;
  if (!projectId) return { projectId: null, badges: {} };
  const badges: Partial<Record<ActivityModuleId, ModuleActivityBadge>> = {};
  const hub = deriveHubBadge(input);
  if (hub) badges.hub = hub;
  const design = deriveDesignBadge(input.designActivity, projectId);
  if (design) badges.design = design;
  const capture = deriveCaptureBadge(input.captureDrafts, projectId);
  if (capture) badges.capture = capture;
  // Brief/Ops have no authoritative rail signal source yet; omit rather than invent counts.
  return { projectId, badges };
}

const SIGNAL_MESSAGE_KEYS: Record<ActivitySignalKind, string> = {
  hub_attention: "shell.rail.activity.hub.attention",
  hub_active_runs: "shell.rail.activity.hub.activeRuns",
  design_failed: "shell.rail.activity.design.failed",
  design_variants_ready: "shell.rail.activity.design.variantsReady",
  design_awaiting_decision: "shell.rail.activity.design.awaitingDecision",
  design_rendering: "shell.rail.activity.design.rendering",
  design_generating: "shell.rail.activity.design.generating",
  capture_failed: "shell.rail.activity.capture.failed",
  capture_queued: "shell.rail.activity.capture.queued",
};

export function activitySignalMessageKey(kind: ActivitySignalKind, count?: number): string {
  const base = SIGNAL_MESSAGE_KEYS[kind];
  return count === 1 ? `${base}.one` : base;
}

export type ActivityTranslate = (
  key: string,
  params?: Record<string, string | number>,
) => string;

/** Builds the localized accessible summary/tooltip text for a module activity badge. */
export function formatActivityBadgeLabel(
  badge: ModuleActivityBadge,
  t: ActivityTranslate,
  formatNumber: (value: number) => string = (value) => String(value),
): string {
  return badge.signals
    .map((signal) =>
      t(activitySignalMessageKey(signal.kind, signal.count), {
        count: formatNumber(signal.count),
      }),
    )
    .join(", ");
}
