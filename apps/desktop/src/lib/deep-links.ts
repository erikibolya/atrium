/**
 * Canonical desktop deep-link builders for shell/module navigation.
 *
 * Links carry validated UUID references only — never credentials, tokens or free-form text.
 * The `atrium://open?...` grammar mirrors `src-tauri/src/deeplink.rs`; the in-app query form
 * mirrors `parseStudioRouteParams` (`?window=studio&project_id=...&study_id=...`).
 */
import type { DeepLinkAction } from "./runtime/types";

const UUID_PATTERN = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

function uuidParam(value: string | null | undefined): string | null {
  if (typeof value !== "string") return null;
  const trimmed = value.trim();
  return UUID_PATTERN.test(trimmed) ? trimmed.toLowerCase() : null;
}

const BRIEF_NODE_ID_PATTERN = /^[A-Za-z0-9._-]{1,64}$/;
const SCREEN_ID_PATTERN = /^[A-Za-z0-9._:-]{1,64}$/;
const MAX_SELECTED_NODE_IDS = 32;

function positiveIntParam(value: number | null | undefined): string | null {
  if (typeof value !== "number" || !Number.isSafeInteger(value) || value < 1) return null;
  return String(value);
}

function briefNodeIdParam(value: string | null | undefined): string | null {
  if (typeof value !== "string") return null;
  return BRIEF_NODE_ID_PATTERN.test(value) ? value : null;
}

/** Serializes a bounded ordered list of Brief node ids (comma separated, validated). */
function selectedNodeIdsParam(values: unknown): string | null {
  if (!Array.isArray(values)) return null;
  const unique: string[] = [];
  for (const value of values) {
    if (typeof value !== "string" || !BRIEF_NODE_ID_PATTERN.test(value)) continue;
    if (!unique.includes(value)) unique.push(value);
  }
  if (unique.length === 0 || unique.length > MAX_SELECTED_NODE_IDS) return null;
  return unique.join(",");
}

export interface BriefSelectionState {
  selected_node_ids?: string[];
  selected_sketch_id?: string | null;
  [key: string]: unknown;
}

/**
 * Sanitizes persisted/origin Brief selection state before it is used for navigation. Invalid or
 * stale-looking fields are dropped instead of reaching route keys or the Brief editor unchecked;
 * unknown keys never round-trip through deep links or UI state.
 */
export function normalizeBriefSelectionState(raw: unknown): BriefSelectionState | undefined {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return undefined;
  const record = raw as Record<string, unknown>;
  const rawIds = record.selected_node_ids;
  const nodeIds: string[] = [];
  if (Array.isArray(rawIds)) {
    for (const value of rawIds) {
      if (typeof value !== "string" || !BRIEF_NODE_ID_PATTERN.test(value)) continue;
      if (nodeIds.length >= MAX_SELECTED_NODE_IDS) break;
      if (!nodeIds.includes(value)) nodeIds.push(value);
    }
  }
  const rawSketchId = record.selected_sketch_id;
  const sketchId =
    typeof rawSketchId === "string" && BRIEF_NODE_ID_PATTERN.test(rawSketchId)
      ? rawSketchId
      : undefined;
  if (nodeIds.length === 0 && !sketchId) return undefined;
  return {
    ...(nodeIds.length > 0 ? { selected_node_ids: nodeIds } : {}),
    ...(sketchId ? { selected_sketch_id: sketchId } : {}),
  };
}

function screenParam(value: string | null | undefined): string | null {
  if (typeof value !== "string") return null;
  return SCREEN_ID_PATTERN.test(value) ? value : null;
}

export interface DesignStudyTarget {
  projectId: string;
  studyId: string;
  variantId?: string;
}

export interface BriefStepTarget {
  projectId: string;
  briefId?: string;
  revision?: number;
  nodeId?: string;
  screen?: string;
  studyId?: string;
  variantId?: string;
  /** Persisted original Brief selection (node ids and sketch id). */
  selectedNodeIds?: string[];
  selectedSketchId?: string | null;
}

function buildTargetParams(
  window: "studio" | "brief",
  target: BriefStepTarget,
): URLSearchParams {
  const params = new URLSearchParams();
  params.set("window", window);
  const projectId = uuidParam(target.projectId);
  if (projectId) params.set("project_id", projectId);
  const briefId = uuidParam(target.briefId);
  if (briefId) params.set("brief_id", briefId);
  const revision = positiveIntParam(target.revision);
  if (revision) params.set("brief_revision", revision);
  const nodeId = briefNodeIdParam(target.nodeId);
  if (nodeId) params.set("node_id", nodeId);
  const screen = screenParam(target.screen);
  if (screen) params.set("screen", screen);
  const studyId = uuidParam(target.studyId);
  if (studyId) params.set("study_id", studyId);
  const variantId = uuidParam(target.variantId);
  if (variantId) params.set("variant_id", variantId);
  const selectedNodeIds = selectedNodeIdsParam(target.selectedNodeIds);
  if (selectedNodeIds) params.set("selected_node_ids", selectedNodeIds);
  const selectedSketchId = briefNodeIdParam(target.selectedSketchId ?? undefined);
  if (selectedSketchId) params.set("selected_sketch_id", selectedSketchId);
  return params;
}

/**
 * Builds the `atrium://open?window=studio&project_id=...&study_id=...` deep link targeting a
 * Studio study detail. Invalid ids are omitted rather than emitted unchecked.
 */
export function designStudyDeepLink(target: DesignStudyTarget): string {
  const params = new URLSearchParams();
  params.set("window", "studio");
  const projectId = uuidParam(target.projectId);
  const studyId = uuidParam(target.studyId);
  if (projectId) params.set("project_id", projectId);
  if (studyId) params.set("study_id", studyId);
  const variantId = uuidParam(target.variantId);
  if (variantId) params.set("variant_id", variantId);
  return `atrium://open?${params.toString()}`;
}

/** Builds the in-app Studio route query (`?window=studio&project_id=...&study_id=...`). */
export function designStudyRouteQuery(target: DesignStudyTarget): string {
  const params = new URLSearchParams();
  params.set("window", "studio");
  const projectId = uuidParam(target.projectId);
  const studyId = uuidParam(target.studyId);
  if (projectId) params.set("project_id", projectId);
  if (studyId) params.set("study_id", studyId);
  const variantId = uuidParam(target.variantId);
  if (variantId) params.set("variant_id", variantId);
  return `?${params.toString()}`;
}

/** Builds the deep link back from a Study to its exact Brief step and variant. */
export function briefStepDeepLink(target: BriefStepTarget): string {
  return `atrium://open?${buildTargetParams("brief", target).toString()}`;
}

/** Builds the in-app Brief route query returning to the exact original selection. */
export function briefStepRouteQuery(target: BriefStepTarget): string {
  return `?${buildTargetParams("brief", target).toString()}`;
}

/** Builds a safe project-content fallback deep link (Brief list, no Brief target). */
export function briefProjectDeepLink(projectId: string): string {
  const params = new URLSearchParams();
  params.set("window", "brief");
  const id = uuidParam(projectId);
  if (id) params.set("project_id", id);
  return `atrium://open?${params.toString()}`;
}

/** Builds the `atrium://open?window=hub&project_id=...&task_id=...` deep link for a task. */
export function hubTaskDeepLink(target: { projectId?: string; taskId: string }): string {
  const params = new URLSearchParams();
  params.set("window", "hub");
  const projectId = uuidParam(target.projectId);
  const taskId = uuidParam(target.taskId);
  if (projectId) params.set("project_id", projectId);
  if (taskId) params.set("task_id", taskId);
  return `atrium://open?${params.toString()}`;
}

/** Serializes a validated deep-link action into the `atrium://open?...` grammar. */
export function deepLinkFromAction(action: DeepLinkAction): string {
  const params = new URLSearchParams();
  params.set("window", action.window);
  for (const key of [
    "project_id",
    "study_id",
    "task_id",
    "run_id",
    "round_id",
    "brief_id",
    "variant_id",
  ] as const) {
    const value = uuidParam(action[key]);
    if (value) params.set(key, value);
  }
  const revision = positiveIntParam(action.brief_revision);
  if (revision) params.set("brief_revision", revision);
  const nodeId = briefNodeIdParam(action.node_id);
  if (nodeId) params.set("node_id", nodeId);
  const screen = screenParam(action.screen);
  if (screen) params.set("screen", screen);
  const selectedNodeIds = selectedNodeIdsParam(action.selected_node_ids);
  if (selectedNodeIds) params.set("selected_node_ids", selectedNodeIds);
  const selectedSketchId = briefNodeIdParam(action.selected_sketch_id ?? undefined);
  if (selectedSketchId) params.set("selected_sketch_id", selectedSketchId);
  return `atrium://open?${params.toString()}`;
}
