import type * as React from "react";
import { CaptureModule, type CaptureModuleProps } from "./CaptureModule";

/**
 * Route/window descriptor for the shell to mount the Capture module without editing shared
 * shell routing files from this module (P6-05 integration handoff).
 */
export interface CaptureRouteDescriptor {
  id: "capture";
  windowLabel: "capture";
  labelKey: "capture.title";
  matches: (windowLabel: string) => boolean;
  component: (props: CaptureModuleProps) => React.ReactElement;
}

export const captureRouteDescriptor: CaptureRouteDescriptor = {
  id: "capture",
  windowLabel: "capture",
  labelKey: "capture.title",
  matches: (windowLabel) => windowLabel === "capture",
  component: (props) => <CaptureModule {...props} />,
};
