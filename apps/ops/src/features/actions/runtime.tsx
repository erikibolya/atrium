import * as React from "react";
import type { OpsApi } from "../../lib/types";

export interface OpsActionRuntimeValue {
  api: OpsApi;
  onAuthError?: (error: unknown) => boolean;
  /** True when the credential is a read-only PAT (mutation gate copy). */
  readOnly: boolean;
}

const OpsActionRuntimeContext = React.createContext<OpsActionRuntimeValue | null>(null);

/**
 * Supplies the Ops API client and auth-error handler to action controls mounted through the
 * P7-02 `renderAction` seam. The shell owns the API/session; controls never store credentials.
 */
export function OpsActionRuntimeProvider({
  api,
  onAuthError,
  readOnly = false,
  children,
}: {
  api: OpsApi;
  onAuthError?: (error: unknown) => boolean;
  readOnly?: boolean;
  children: React.ReactNode;
}) {
  const value = React.useMemo<OpsActionRuntimeValue>(
    () => ({
      api,
      ...(onAuthError ? { onAuthError } : {}),
      readOnly,
    }),
    [api, onAuthError, readOnly],
  );
  return (
    <OpsActionRuntimeContext.Provider value={value}>
      {children}
    </OpsActionRuntimeContext.Provider>
  );
}

export function useOpsActionRuntime(): OpsActionRuntimeValue {
  const runtime = React.useContext(OpsActionRuntimeContext);
  if (!runtime) {
    throw new Error("Ops action controls must be rendered within OpsActionRuntimeProvider.");
  }
  return runtime;
}
