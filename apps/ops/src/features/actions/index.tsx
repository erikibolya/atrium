import * as React from "react";
import type { OpsActionContext, OpsActionRenderer } from "../action-slot";
import {
  AccountSessionsActionControl,
  AgentTokenActionControl,
  BackupActionControl,
  LoopActionControl,
  PatActionControl,
  RunActionControl,
  SessionActionControl,
  UnknownActionNotice,
  WorkerActionControl,
} from "./controls";
import { useOpsActionRuntime } from "./runtime";

export { ReasonedActionDialog } from "./ReasonedActionDialog";
export type {
  ReasonedActionDialogProps,
  ReasonedActionReceipt,
} from "./ReasonedActionDialog";
export {
  OPS_ACTION_NOTE_MAX_CHARS,
  OPS_ACTION_REASON_CODES,
  OPS_ACTION_REASON_LABEL_KEYS,
  hasControlChars,
  isOpsActionReasonCode,
  noteCharCount,
  validateActionNote,
} from "./reason-codes";
export type { NoteValidationError, ReasonedActionBody } from "./reason-codes";
export { formatActionError } from "./errors";
export type { ActionErrorView } from "./errors";
export { OpsActionRuntimeProvider, useOpsActionRuntime } from "./runtime";
export type { OpsActionRuntimeValue } from "./runtime";
export { generateIdempotencyKey } from "../../lib/api";

/** Renders the P7-03 action controls for one `OpsActionSlot` target. */
export function OpsActionHost({ context }: { context: OpsActionContext }) {
  const runtime = useOpsActionRuntime();
  const { target, canMutate, refresh } = context;
  switch (target.kind) {
    case "worker":
      return (
        <WorkerActionControl
          target={target}
          canMutate={canMutate}
          runtime={runtime}
          {...(refresh ? { refresh } : {})}
        />
      );
    case "run":
      return (
        <RunActionControl
          target={target}
          canMutate={canMutate}
          runtime={runtime}
          {...(refresh ? { refresh } : {})}
        />
      );
    case "loop":
      return (
        <LoopActionControl
          target={target}
          canMutate={canMutate}
          runtime={runtime}
          {...(refresh ? { refresh } : {})}
        />
      );
    case "pat":
      return (
        <PatActionControl
          target={target}
          canMutate={canMutate}
          runtime={runtime}
          {...(refresh ? { refresh } : {})}
        />
      );
    case "agent_token":
      return (
        <AgentTokenActionControl
          target={target}
          canMutate={canMutate}
          runtime={runtime}
          {...(refresh ? { refresh } : {})}
        />
      );
    case "session":
      return (
        <SessionActionControl
          target={target}
          canMutate={canMutate}
          runtime={runtime}
          {...(refresh ? { refresh } : {})}
        />
      );
    case "account":
      return (
        <AccountSessionsActionControl
          target={target}
          canMutate={canMutate}
          runtime={runtime}
          {...(refresh ? { refresh } : {})}
        />
      );
    case "backup":
      return (
        <BackupActionControl
          target={target}
          canMutate={canMutate}
          runtime={runtime}
          {...(refresh ? { refresh } : {})}
        />
      );
    default:
      return <UnknownActionNotice kind={(target as { kind: string }).kind} />;
  }
}

/**
 * Default renderer passed to `<OpsApp renderAction={opsActionRenderer}>` by the Ops entrypoint.
 * The stable function identity lets views distinguish the built-in P7-03 controls from a custom
 * test renderer (e.g. for optional new target kinds).
 */
export function opsActionRenderer(context: OpsActionContext): React.ReactNode {
  return <OpsActionHost context={context} />;
}

export const defaultOpsActionRenderer: OpsActionRenderer = opsActionRenderer;

const builtInRenderers = new WeakSet<OpsActionRenderer>();

/** Marks the shell-wrapped built-in renderer so views can mount P7-03-only target kinds. */
export function markBuiltInOpsActionRenderer(renderer: OpsActionRenderer): OpsActionRenderer {
  builtInRenderers.add(renderer);
  return renderer;
}

export function isBuiltInOpsActionRenderer(renderer?: OpsActionRenderer): boolean {
  return renderer ? builtInRenderers.has(renderer) : false;
}
