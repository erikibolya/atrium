import type * as React from "react";
import { HubModule, type HubModuleProps } from "./HubModule";

/**
 * Route/window descriptor for the shell to mount the Hub module without editing shared shell
 * routing files from this module.
 */
export interface HubRouteDescriptor {
  id: "hub";
  windowLabel: "hub";
  labelKey: "hub.title";
  defaultView: "board";
  matches: (windowLabel: string) => boolean;
  component: (props: HubModuleProps) => React.ReactElement;
}

export const hubRouteDescriptor: HubRouteDescriptor = {
  id: "hub",
  windowLabel: "hub",
  labelKey: "hub.title",
  defaultView: "board",
  matches: (windowLabel) => windowLabel === "hub",
  component: (props) => <HubModule {...props} />,
};
