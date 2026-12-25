import type * as React from "react";
import { StudioModule, type StudioModuleProps } from "./StudioModule";

/**
 * Route/window descriptor for the shell to mount Atrium Design without editing shared shell
 * routing files from this module. The window/code label stays `studio`; the product name is
 * always "Atrium Design".
 */
export interface StudioRouteDescriptor {
  id: "studio";
  windowLabel: "studio";
  productName: "Atrium Design";
  labelKey: "studio.title";
  matches: (windowLabel: string) => boolean;
  component: (props: StudioModuleProps) => React.ReactElement;
  /** Extracts deep-link/query params (project_id/study_id/variant_id or camelCase variants). */
  parseParams?: (search: string) => {
    projectId?: string;
    studyId?: string;
    variantId?: string;
  };
}

const UUID_PATTERN = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

function routeUuid(value: string | null): string | undefined {
  const trimmed = value?.trim();
  return trimmed && UUID_PATTERN.test(trimmed) ? trimmed.toLowerCase() : undefined;
}

export function parseStudioRouteParams(search: string): {
  projectId?: string;
  studyId?: string;
  variantId?: string;
} {
  let params: URLSearchParams;
  try {
    params = new URLSearchParams(search.startsWith("?") ? search.slice(1) : search);
  } catch {
    return {};
  }
  const projectId = routeUuid(params.get("project_id") ?? params.get("projectId"));
  const studyId = routeUuid(params.get("study_id") ?? params.get("studyId"));
  const variantId = routeUuid(params.get("variant_id") ?? params.get("variantId"));
  return {
    ...(projectId ? { projectId } : {}),
    ...(studyId ? { studyId } : {}),
    ...(variantId ? { variantId } : {}),
  };
}

export const studioRouteDescriptor: StudioRouteDescriptor = {
  id: "studio",
  windowLabel: "studio",
  productName: "Atrium Design",
  labelKey: "studio.title",
  matches: (windowLabel) => windowLabel === "studio",
  component: (props) => <StudioModule {...props} />,
  parseParams: parseStudioRouteParams,
};
