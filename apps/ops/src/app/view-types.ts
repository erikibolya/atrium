import type { OpsActionRenderer } from "../features/action-slot";
import type { OpsPermissions } from "../lib/permissions";
import type { OpsApi } from "../lib/types";

export type OpsView =
  | "overview"
  | "workers"
  | "queue"
  | "logs"
  | "metrics"
  | "alerts"
  | "storage"
  | "access"
  | "audit";

export interface OpsViewProps {
  api: OpsApi;
  permissions: OpsPermissions;
  refreshKey: number;
  onAuthError: (error: unknown) => boolean;
  renderAction?: OpsActionRenderer;
  onNavigate?: (view: OpsView) => void;
}
