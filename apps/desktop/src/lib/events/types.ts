/**
 * Realtime event envelope types mirroring `atrium-contracts::events` / `schemas/events.schema.json`
 * (docs/CONTRACTS.md §4). Wire fields stay snake_case; unknown fields/types are tolerated.
 */

export const STREAM_RESET_EVENT = "stream.reset";

export interface EventActor {
  kind: string;
  id: string;
}

export interface EventResource {
  kind: string;
  id: string;
  revision?: number;
}

export interface EventEnvelope<P = Record<string, unknown>> {
  id: string;
  seq: number;
  stream_id: string;
  type: string;
  version: number;
  project_id: string | null;
  occurred_at: string;
  actor: EventActor;
  resource?: EventResource;
  payload: P;
}

export interface StreamResetPayload {
  reason: "cursor_expired" | "stream_reset" | string;
  snapshot_required: boolean;
}

/** Known event types the desktop cache bridge understands; unknown types are ignored. */
export const KNOWN_EVENT_TYPES: ReadonlySet<string> = new Set([
  "project.created",
  "project.updated",
  "project.archived",
  "project.restored",
  "project.deleted",
  "project.permanently_deleted",
  "team.created",
  "team.updated",
  "team.archived",
  "team.restored",
  "team.default_changed",
  "team.deleted",
  "membership.added",
  "membership.updated",
  "membership.removed",
  "token.created",
  "token.rotated",
  "token.revoked",
  "task.created",
  "task.updated",
  "task.status_changed",
  "task.feedback_updated",
  "task.unblocked",
  "task.split",
  "task.deleted",
  "task.permanently_deleted",
  "run.created",
  "run.status_changed",
  "run.event",
  "review.decision",
  "worker.registered",
  "worker.status_changed",
  "worker.stale_build",
  "artifact.created",
  "loop.updated",
  "capture.created",
  "capture.updated",
  "capture.evidence_missing",
  "capture.evidence_restored",
  "round.created",
  "design.study_created",
  "design.study_updated",
  "design.brief_approved",
  "design.brief_rejected",
  "design.generation_requested",
  "design.generation_started",
  "design.generation_completed",
  "design.generation_failed",
  "design.generation_cancelled",
  "design.round_render_requested",
  "design.round_render_started",
  "design.round_ready",
  "design.round_failed",
  "design.variant_ready",
  "design.variant_decided",
  "design.revision_requested",
  "design.decision_recorded",
  "design.comment_created",
  "design.handoff_created",
  "design.handoff_pending_rebuild",
  "design.handoff_restored",
  "design.render.requested",
  "design.render.retried",
  "design.render.completed",
  "design.render.failed",
  "design.render.cancelled",
  "preview.rebuild.requested",
  "preview.rebuild.dispatched",
  "preview.rebuild.failed",
  "preview.rebuild.succeeded",
  "knowledge.proposed",
  "knowledge.activated",
  "knowledge.superseded",
  "knowledge.approved",
  "knowledge.rejected",
  "knowledge.curated",
  "budget.updated",
  "budget.exhausted",
  "budget.wait_started",
  "budget.wait_cleared",
  "budget.boost_granted",
  "budget.boost_revoked",
  "budget.boost_expired",
  "budget.spend_recorded",
  "audit.created",
  "audit.report_created",
  "audit.remediation_created",
  "supervisor.plan_published",
  "supervisor.queue_started",
  "supervisor.queue_stopped",
  "supervisor.command_cancelled",
  "supervisor.project_drained",
  "supervisor.ready_incident_opened",
  "supervisor.ready_incident_resolved",
  "supervisor.deploy_drain_started",
  "supervisor.deploy_drain_drained",
  "supervisor.deploy_drain_timed_out",
  "supervisor.deploy_drain_resumed",
  "worker.update_requested",
  "worker.update_verified",
  "worker.update_draining",
  "worker.update_installed",
  "worker.update_restarted",
  "worker.update_failed",
  "checkout.sync_requested",
  "checkout.sync_completed",
  "checkout.sync_skipped",
  "checkout.sync_failed",
  "checkout.sync_retry_scheduled",
  "environment.created",
  "environment.updated",
  "environment.deleted",
  "environment.deployment_status_changed",
  "environment.push_observed",
  "environment.candidate_created",
  "task.stop_requested",
  "proof.confirmed",
  "comment.created",
  "comment.updated",
  "comment.deleted",
  "notification.created",
  "notification.read",
  "notification.read_all",
  "notification.updated",
]);

const EVENT_TYPE_PATTERN = /^[a-z0-9][a-z0-9._]*$/;

/** Rebuilds can change a variant or its recovery options without changing the study revision. */
export function isStudioEvent(type: string): boolean {
  return type.startsWith("design.") || (type.startsWith("preview.rebuild.") && KNOWN_EVENT_TYPES.has(type));
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/**
 * Parses and structurally validates an event envelope JSON string. Unknown fields are ignored;
 * malformed envelopes return null instead of throwing.
 */
export function parseEventEnvelope(json: string): EventEnvelope | null {
  let raw: unknown;
  try {
    raw = JSON.parse(json);
  } catch {
    return null;
  }
  return normalizeEventEnvelope(raw);
}

/** Structural envelope validation/normalization for parsed JSON values. */
export function normalizeEventEnvelope(raw: unknown): EventEnvelope | null {
  if (!isRecord(raw)) return null;
  const {
    id,
    seq,
    stream_id,
    type,
    version,
    project_id,
    occurred_at,
    actor,
    resource,
    payload,
  } = raw;
  if (typeof id !== "string" || id.length === 0 || id.length > 128) return null;
  if (typeof seq !== "number" || !Number.isSafeInteger(seq) || seq < 1) return null;
  if (typeof stream_id !== "string" || stream_id.length === 0 || stream_id.length > 160) return null;
  if (typeof type !== "string" || type.length === 0 || type.length > 128) return null;
  if (!EVENT_TYPE_PATTERN.test(type)) return null;
  if (typeof version !== "number" || !Number.isSafeInteger(version) || version < 1) return null;
  if (project_id !== null && project_id !== undefined && typeof project_id !== "string") return null;
  if (typeof occurred_at !== "string" || Number.isNaN(Date.parse(occurred_at))) return null;
  if (!isRecord(actor) || typeof actor.id !== "string" || actor.id.length === 0) return null;
  if (typeof actor.kind !== "string" || actor.kind.length === 0) return null;
  if (!isRecord(payload)) return null;
  let normalizedResource: EventResource | undefined;
  if (resource !== undefined && resource !== null) {
    if (!isRecord(resource)) return null;
    if (typeof resource.kind !== "string" || typeof resource.id !== "string") return null;
    normalizedResource = { kind: resource.kind, id: resource.id };
    if (resource.revision !== undefined && resource.revision !== null) {
      if (
        typeof resource.revision !== "number" ||
        !Number.isSafeInteger(resource.revision) ||
        resource.revision < 0
      ) {
        return null;
      }
      normalizedResource.revision = resource.revision;
    }
  }
  return {
    id,
    seq,
    stream_id,
    type,
    version,
    project_id: typeof project_id === "string" ? project_id : null,
    occurred_at,
    actor: { kind: actor.kind, id: actor.id },
    ...(normalizedResource ? { resource: normalizedResource } : {}),
    payload: payload as Record<string, unknown>,
  };
}

export function isKnownEventType(type: string): boolean {
  return type === STREAM_RESET_EVENT || KNOWN_EVENT_TYPES.has(type);
}

export function isStreamResetEvent(event: EventEnvelope): boolean {
  return event.type === STREAM_RESET_EVENT;
}

export function streamResetPayload(event: EventEnvelope): StreamResetPayload {
  const reason = typeof event.payload.reason === "string" ? event.payload.reason : "stream_reset";
  const snapshotRequired =
    typeof event.payload.snapshot_required === "boolean" ? event.payload.snapshot_required : true;
  return { reason, snapshot_required: snapshotRequired };
}
