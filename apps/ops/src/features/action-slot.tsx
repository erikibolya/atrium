import * as React from "react";

/**
 * Action slot seam for P7-03 operations actions.
 *
 * P7-02 renders tables/details only. P7-03 owns `src/features/actions/**` and can inject action
 * controls (dialogs/buttons) by passing a `renderAction` renderer into `OpsApp` / the views.
 * The renderer receives the target descriptor and the current permissions; views only mount the
 * slot when an action renderer is supplied, so the read-only P7-02 build never invents mutation
 * controls.
 */
export type OpsActionTarget =
  | { kind: "worker"; id: string; name?: string; status?: string }
  | {
      kind: "run";
      id: string;
      status?: string;
      stuck?: boolean;
      taskTitle?: string;
      leaseId?: string;
      leaseExpired?: boolean;
    }
  | { kind: "pat"; id: string; name?: string; state?: string }
  | { kind: "agent_token"; id: string; name?: string; state?: string }
  | { kind: "session"; id: string; accountEmail?: string; current?: boolean }
  | {
      kind: "loop";
      id: string;
      name?: string;
      state?: string;
      projectStatus?: string;
      revision?: number;
    }
  | { kind: "account"; id: string; email?: string; current?: boolean }
  | { kind: "backup"; id: string };

export interface OpsActionContext {
  target: OpsActionTarget;
  canMutate: boolean;
  /** Re-fetch the current Ops view after a successful action (supplied by the shell). */
  refresh?: () => void;
}

export type OpsActionRenderer = (context: OpsActionContext) => React.ReactNode;

export function OpsActionSlot({
  target,
  canMutate,
  renderAction,
}: {
  target: OpsActionTarget;
  canMutate: boolean;
  renderAction?: OpsActionRenderer;
}) {
  if (!renderAction) return null;
  return (
    <div
      data-slot="ops-action-slot"
      data-action-kind={target.kind}
      data-action-id={target.id}
      data-can-mutate={canMutate ? "true" : "false"}
      className="inline-flex items-center gap-1"
    >
      {renderAction({ target, canMutate })}
    </div>
  );
}
