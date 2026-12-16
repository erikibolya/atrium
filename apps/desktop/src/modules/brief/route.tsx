import type * as React from "react";
import { BriefModule, type BriefModuleProps } from "./BriefModule";

/**
 * Route/window descriptor for the shell to mount Atrium Brief without editing shared shell
 * routing files from this module. The window/code label is `brief`.
 */
export interface BriefRouteDescriptor {
  id: "brief";
  windowLabel: "brief";
  productName: "Atrium Brief";
  labelKey: "brief.title";
  matches: (windowLabel: string) => boolean;
  component: (props: BriefModuleProps) => React.ReactElement;
  parseParams?: (search: string) => { projectId?: string };
}

export function parseBriefRouteParams(search: string): { projectId?: string } {
  let params: URLSearchParams;
  try {
    params = new URLSearchParams(search.startsWith("?") ? search.slice(1) : search);
  } catch {
    return {};
  }
  const projectId = params.get("project_id") ?? params.get("projectId") ?? undefined;
  return projectId ? { projectId } : {};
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
