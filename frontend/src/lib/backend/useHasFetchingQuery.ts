import { useQueryClient, type Query, type QueryCacheNotifyEvent } from "@tanstack/react-query";
import { useCallback, useSyncExternalStore } from "react";

const FETCH_EVENTS = new Set<QueryCacheNotifyEvent["type"]>([
  "added",
  "removed",
  "updated",
  "observerAdded",
  "observerRemoved",
  "observerOptionsUpdated",
]);

/** Extracts a safely typed queryKey from a TanStack QueryCache event. */
export function queryEventKey(event: QueryCacheNotifyEvent): readonly unknown[] {
  return (event as { query: Query }).query.queryKey;
}

/** Subscribes to whether any matching query is actively fetching, re-rendering only on false <-> true transitions. */
export function useHasFetchingQuery(
  predicate: ((query: Query) => boolean) | null,
  filterKey?: (key: readonly unknown[]) => boolean,
): boolean {
  const queryClient = useQueryClient();
  const subscribe = useCallback((notify: () => void) => {
    if (predicate === null) return () => undefined;
    return queryClient.getQueryCache().subscribe((event) => {
      if (!FETCH_EVENTS.has(event.type)) return;
      if (filterKey !== undefined && !filterKey(queryEventKey(event))) return;
      notify();
    });
  }, [queryClient, predicate, filterKey]);
  const getSnapshot = useCallback(() => {
    if (predicate === null) return false;
    return queryClient.getQueryCache().findAll().some((q) => q.state.fetchStatus === "fetching" && predicate(q));
  }, [queryClient, predicate]);
  return useSyncExternalStore(subscribe, getSnapshot, () => false);
}
