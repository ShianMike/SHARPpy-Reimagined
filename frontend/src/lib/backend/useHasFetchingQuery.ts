import { useQueryClient, type Query, type QueryCache, type QueryCacheNotifyEvent } from "@tanstack/react-query";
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

/** Mounting a panel can emit many cache events, including during React render. */
export function subscribeQueryActivity(cache: QueryCache, notify: () => void, filterKey?: (key: readonly unknown[]) => boolean): () => void {
  let pending = false;
  const unsubscribe = cache.subscribe((event) => {
    if (pending || !FETCH_EVENTS.has(event.type) || (filterKey && !filterKey(queryEventKey(event)))) return;
    pending = true;
    queueMicrotask(() => {
      if (!pending) return;
      pending = false;
      notify();
    });
  });
  return () => { pending = false; unsubscribe(); };
}

/** Subscribes to whether any matching query is actively fetching, re-rendering only on false <-> true transitions. */
export function useHasFetchingQuery(
  predicate: ((query: Query) => boolean) | null,
  filterKey?: (key: readonly unknown[]) => boolean,
): boolean {
  const queryClient = useQueryClient();
  const subscribe = useCallback((notify: () => void) => {
    if (predicate === null) return () => undefined;
    return subscribeQueryActivity(queryClient.getQueryCache(), notify, filterKey);
  }, [queryClient, predicate, filterKey]);
  const getSnapshot = useCallback(() => {
    if (predicate === null) return false;
    return queryClient.getQueryCache().findAll().some((q) => q.state.fetchStatus === "fetching" && predicate(q));
  }, [queryClient, predicate]);
  return useSyncExternalStore(subscribe, getSnapshot, () => false);
}
