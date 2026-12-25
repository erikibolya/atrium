import * as React from "react";
import { generateIdempotencyKey } from "../../lib/api";
import type { OpsActionCall, OpsActionOptions } from "../../lib/types";
import type {
  ReasonedActionDialogProps,
  ReasonedActionReceipt,
} from "./ReasonedActionDialog";
import type { ReasonedActionBody } from "./reason-codes";
import { useOpsActionRuntime } from "./runtime";

export type ActionDialogConfig = Pick<
  ReasonedActionDialogProps,
  | "title"
  | "description"
  | "targetLabel"
  | "consequence"
  | "consequences"
  | "confirmLabel"
  | "destructive"
  | "defaultReason"
  | "fixedReason"
>;

export interface ActionRequest<T> extends ActionDialogConfig {
  execute: (
    body: ReasonedActionBody,
    options: OpsActionOptions,
  ) => Promise<OpsActionCall<T>>;
  buildReceipt: (call: OpsActionCall<T>) => ReasonedActionReceipt;
  onSuccess?: (call: OpsActionCall<T>) => void;
}

interface StoredRequest {
  config: ActionDialogConfig;
  execute: (
    body: ReasonedActionBody,
    options: OpsActionOptions,
  ) => Promise<OpsActionCall<unknown>>;
  buildReceipt: (call: OpsActionCall<unknown>) => ReasonedActionReceipt;
  onSuccess?: (call: OpsActionCall<unknown>) => void;
}

function storeRequest<T>(request: ActionRequest<T>): StoredRequest {
  const { execute, buildReceipt, onSuccess, ...config } = request;
  return {
    config,
    execute: (body, options) => execute(body, options),
    buildReceipt: (call) => buildReceipt(call as OpsActionCall<T>),
    ...(onSuccess
      ? {
          onSuccess: (call: OpsActionCall<unknown>) =>
            onSuccess(call as OpsActionCall<T>),
        }
      : {}),
  };
}

/**
 * State machine shared by every action control: opens the reasoned dialog, keeps one
 * Idempotency-Key for retries within the same dialog session, surfaces typed errors/receipts,
 * refreshes the Ops view after success and hands auth failures back to the Ops shell.
 */
export function useActionController(refresh?: () => void) {
  const runtime = useOpsActionRuntime();
  const [session, setSession] = React.useState<{
    request: StoredRequest;
    formKey: number;
  } | null>(null);
  const [open, setOpen] = React.useState(false);
  const [busy, setBusy] = React.useState(false);
  const [error, setError] = React.useState<unknown>(undefined);
  const [receipt, setReceipt] = React.useState<ReasonedActionReceipt | null>(null);
  const idempotencyKeyRef = React.useRef<string>("");
  const formKeyRef = React.useRef(0);
  const mountedRef = React.useRef(true);
  const pendingRefreshRef = React.useRef(false);

  React.useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  const openAction = React.useCallback(
    <T,>(request: ActionRequest<T>) => {
      formKeyRef.current += 1;
      idempotencyKeyRef.current = generateIdempotencyKey();
      setSession({ request: storeRequest(request), formKey: formKeyRef.current });
      setBusy(false);
      setError(undefined);
      setReceipt(null);
      setOpen(true);
    },
    [],
  );

  const close = React.useCallback(() => {
    if (busy) return;
    setOpen(false);
    setError(undefined);
    setReceipt(null);
    // Views replace their panels with a loading state while refetching, which unmounts the
    // action slot (and this dialog). Defer the view refresh until the receipt is closed so the
    // success/replay receipt stays visible, then refresh authoritative server state.
    if (pendingRefreshRef.current) {
      pendingRefreshRef.current = false;
      refresh?.();
    }
  }, [busy, refresh]);

  const submit = React.useCallback(
    (body: ReasonedActionBody) => {
      if (!session || busy) return;
      setBusy(true);
      setError(undefined);
      if (!idempotencyKeyRef.current) {
        idempotencyKeyRef.current = generateIdempotencyKey();
      }
      session.request
        .execute(body, { idempotencyKey: idempotencyKeyRef.current })
        .then((call) => {
          if (!mountedRef.current) return;
          const nextReceipt = session.request.buildReceipt(call);
          setReceipt(nextReceipt);
          pendingRefreshRef.current = true;
          setBusy(false);
          session.request.onSuccess?.(call);
        })
        .catch((caught: unknown) => {
          if (!mountedRef.current) return;
          if (runtime.onAuthError?.(caught)) {
            setBusy(false);
            setOpen(false);
            return;
          }
          setError(caught);
          setBusy(false);
        });
    },
    [session, busy, refresh, runtime],
  );

  const dialog: ReasonedActionDialogProps | null = session
    ? {
        open,
        ...session.request.config,
        busy,
        ...(error !== undefined ? { error } : {}),
        receipt,
        formKey: session.formKey,
        onCancel: close,
        onCloseReceipt: close,
        onSubmit: submit,
      }
    : null;

  return { openAction, close, dialog };
}
