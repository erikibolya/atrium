import type * as React from "react";
import { BriefModule, type BriefModuleProps } from "./BriefModule";
import type { BriefDesignStudyState } from "./types";

/**
 * Route/window descriptor for the shell to mount Atrium Brief without editing shared shell
 * routing files from this module. The window/code label is `brief`.
 */
export interface BriefRouteParams {
  projectId?: string;
  briefId?: string;
  revision?: number;
  nodeId?: string;
  screen?: string;
  studyId?: string;
  variantId?: string;
  state?: BriefDesignStudyState;
}

export interface BriefRouteDescriptor {
  id: "brief";
  windowLabel: "brief";
  productName: "Atrium Brief";
  labelKey: "brief.title";
  matches: (windowLabel: string) => boolean;
  component: (props: BriefModuleProps) => React.ReactElement;
  parseParams?: (search: string) => BriefRouteParams;
}

const UUID_PATTERN = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
const NODE_ID_PATTERN = /^[A-Za-z0-9._-]{1,64}$/;
const SCREEN_PATTERN = /^[A-Za-z0-9._:-]{1,64}$/;
const MAX_SELECTED_NODE_IDS = 32;

function routeUuid(value: string | null): string | undefined {
  const trimmed = value?.trim();
  return trimmed && UUID_PATTERN.test(trimmed) ? trimmed.toLowerCase() : undefined;
}

function routeSelection(params: URLSearchParams): BriefDesignStudyState | undefined {
  const selectedNodeIds: string[] = [];
  for (const raw of params.getAll("selected_node_ids")) {
    for (const part of raw.split(",")) {
      const id = part.trim();
      if (!NODE_ID_PATTERN.test(id) || selectedNodeIds.includes(id)) continue;
      if (selectedNodeIds.length < MAX_SELECTED_NODE_IDS) selectedNodeIds.push(id);
    }
  }
  const rawSketchId = params.get("selected_sketch_id")?.trim();
  const selectedSketchId =
    rawSketchId && NODE_ID_PATTERN.test(rawSketchId) ? rawSketchId : undefined;
  if (selectedNodeIds.length === 0 && !selectedSketchId) return undefined;
  return {
    ...(selectedNodeIds.length > 0 ? { selected_node_ids: selectedNodeIds } : {}),
    ...(selectedSketchId ? { selected_sketch_id: selectedSketchId } : {}),
  };
}

export function parseBriefRouteParams(search: string): BriefRouteParams {
  let params: URLSearchParams;
  try {
    params = new URLSearchParams(search.startsWith("?") ? search.slice(1) : search);
  } catch {
    return {};
  }
  const projectId = routeUuid(params.get("project_id") ?? params.get("projectId"));
  const briefId = routeUuid(params.get("brief_id") ?? params.get("briefId"));
  const studyId = routeUuid(params.get("study_id") ?? params.get("studyId"));
  const variantId = routeUuid(params.get("variant_id") ?? params.get("variantId"));
  const rawRevision = params.get("brief_revision") ?? params.get("revision");
  const parsedRevision = rawRevision && /^\d+$/.test(rawRevision) ? Number(rawRevision) : NaN;
  const revision =
    Number.isSafeInteger(parsedRevision) && parsedRevision >= 1 ? parsedRevision : undefined;
  const rawNodeId = params.get("node_id") ?? params.get("nodeId");
  const nodeId = rawNodeId && NODE_ID_PATTERN.test(rawNodeId) ? rawNodeId : undefined;
  const rawScreen = params.get("screen");
  const screen = rawScreen && SCREEN_PATTERN.test(rawScreen) ? rawScreen : undefined;
  const state = routeSelection(params);
  return {
    ...(projectId ? { projectId } : {}),
    ...(briefId ? { briefId } : {}),
    ...(revision ? { revision } : {}),
    ...(nodeId ? { nodeId } : {}),
    ...(screen ? { screen } : {}),
    ...(studyId ? { studyId } : {}),
    ...(variantId ? { variantId } : {}),
    ...(state ? { state } : {}),
  };
}

export const briefRouteDescriptor: BriefRouteDescriptor = {
  id: "brief",
  windowLabel: "brief",
  productName: "Atrium Brief",
  labelKey: "brief.title",
  matches: (windowLabel) => windowLabel === "brief",
  component: (props) => <BriefModule {...props} />,
  parseParams: parseBriefRouteParams,
};

export type { BriefModuleProps };
