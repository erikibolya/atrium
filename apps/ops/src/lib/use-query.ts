import * as React from "react";
import { isAbortError } from "./errors";

export interface OpsQueryState<T> {
  data?: T;
  loading: boolean;
  error?: unknown;
}

/**
 * Small abortable data-loading hook used by Ops views. Auth errors are reported to
 * `onAuthError` (returning true means the caller handled them, e.g. session expired) and never
 * rendered as ordinary view errors.
 */
export function useOpsQuery<T>(
  loader: (signal: AbortSignal) => Promise<T>,
  deps: React.DependencyList,
  onAuthError?: (error: unknown) => boolean,
): OpsQueryState<T> & { reload: () => void } {
  const [state, setState] = React.useState<OpsQueryState<T>>({
    loading: true,
  });
  const [reloadKey, setReloadKey] = React.useState(0);
  const loaderRef = React.useRef(loader);
  loaderRef.current = loader;
  const authRef = React.useRef(onAuthError);
  authRef.current = onAuthError;

  React.useEffect(() => {
    const controller = new AbortController();
    let active = true;
    setState({ loading: true });
    loaderRef
      .current(controller.signal)
      .then((data) => {
        if (!active) return;
        setState({ data, loading: false });
      })
      .catch((error: unknown) => {
        if (!active || isAbortError(error)) return;
        if (authRef.current?.(error)) {
          setState({ loading: false });
          return;
        }
        setState({ loading: false, error });
      });
    return () => {
      active = false;
      controller.abort();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [...deps, reloadKey]);

  const reload = React.useCallback(() => setReloadKey((key) => key + 1), []);
  return { ...state, reload };
}
