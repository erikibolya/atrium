import * as React from "react";
import { isAbortError } from "./errors";
import type { CursorPage } from "./types";

export interface PagedQueryState<T> {
  items: T[];
  hasMore: boolean;
  nextCursor?: string;
  loading: boolean;
  loadingMore: boolean;
  error?: unknown;
  reload: () => void;
  loadMore: () => void;
}

/**
 * Cursor-paginated list loader for Ops admin read tables. Re-runs (and aborts the previous
 * request) when the serialized query or explicit deps change; `loadMore` appends the next page.
 */
export function usePagedQuery<T, Q extends object>(
  loader: (query: Q & { cursor?: string }, signal?: AbortSignal) => Promise<CursorPage<T>>,
  query: Q,
  deps: React.DependencyList,
  onAuthError?: (error: unknown) => boolean,
): PagedQueryState<T> {
  const [items, setItems] = React.useState<T[]>([]);
  const [nextCursor, setNextCursor] = React.useState<string | undefined>(undefined);
  const [hasMore, setHasMore] = React.useState(false);
  const [loading, setLoading] = React.useState(true);
  const [loadingMore, setLoadingMore] = React.useState(false);
  const [error, setError] = React.useState<unknown>(undefined);
  const [reloadKey, setReloadKey] = React.useState(0);
  const loaderRef = React.useRef(loader);
  loaderRef.current = loader;
  const authRef = React.useRef(onAuthError);
  authRef.current = onAuthError;
  const queryKey = JSON.stringify(query);
  const requestRef = React.useRef(0);
  const latestQueryRef = React.useRef(query);
  latestQueryRef.current = query;

  React.useEffect(() => {
    const controller = new AbortController();
    const requestId = ++requestRef.current;
    setLoading(true);
    setLoadingMore(false);
    setError(undefined);
    loaderRef
      .current(latestQueryRef.current, controller.signal)
      .then((page) => {
        if (requestId !== requestRef.current) return;
        setItems(page.items);
        setNextCursor(page.next_cursor);
        setHasMore(page.has_more);
        setLoading(false);
      })
      .catch((caught: unknown) => {
        if (requestId !== requestRef.current || isAbortError(caught)) return;
        if (authRef.current?.(caught)) {
          setLoading(false);
          return;
        }
        setError(caught);
        setLoading(false);
      });
    return () => controller.abort();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [queryKey, reloadKey, ...deps]);

  const reload = React.useCallback(() => setReloadKey((key) => key + 1), []);

  const loadMore = React.useCallback(() => {
    if (!nextCursor || loadingMore) return;
    const cursor = nextCursor;
    const requestId = ++requestRef.current;
    setLoadingMore(true);
    loaderRef
      .current({ ...latestQueryRef.current, cursor })
      .then((page) => {
        if (requestId !== requestRef.current) return;
        setItems((previous) => [...previous, ...page.items]);
        setNextCursor(page.next_cursor);
        setHasMore(page.has_more);
        setLoadingMore(false);
      })
      .catch((caught: unknown) => {
        if (requestId !== requestRef.current) return;
        if (authRef.current?.(caught)) {
          setLoadingMore(false);
          return;
        }
        setError(caught);
        setLoadingMore(false);
      });
  }, [nextCursor, loadingMore]);

  return { items, hasMore, nextCursor, loading, loadingMore, error, reload, loadMore };
}
