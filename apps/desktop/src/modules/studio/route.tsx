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
  /** Extracts deep-link/query params (project_id/study_id or camelCase variants). */
  parseParams?: (search: string) => { projectId?: string; studyId?: string };
}

export function parseStudioRouteParams(search: string): {
  projectId?: string;
  studyId?: string;
} {
  let params: URLSearchParams;
  try {
    params = new URLSearchParams(search.startsWith("?") ? search.slice(1) : search);
  } catch {
    return {};
  }
  const projectId = params.get("project_id") ?? params.get("projectId") ?? undefined;
  const studyId = params.get("study_id") ?? params.get("studyId") ?? undefined;
  return {
    ...(projectId ? { projectId } : {}),
    ...(studyId ? { studyId } : {}),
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
