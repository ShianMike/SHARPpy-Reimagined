import { useEffect } from "react";
import { useIsMutating, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useBackendClient } from "../../lib/backend/BackendProvider";
import { BASE_QUERY_OPTIONS } from "../../lib/backend/queryOptions";
import { useSoundingStore } from "../../stores/soundingStore";
import { useUpdateStore } from "../../stores/updateStore";
import { useUiStore } from "../../stores/uiStore";
import type { ImageMode, RenderChoice } from "../../types/soundings";
import type { ViewRequest } from "../../types/soundingView";
import { appendEdit, INITIAL_VIEW } from "./viewHistory";

export function useSoundingView(id: string, choice: RenderChoice, quality: ImageMode, timeIndex = 0, reserveLocator = false) {
  const client = useBackendClient();
  const layout = useUiStore((store) => store.soundingLayout);
  const summary = useSoundingStore((store) => store.open.find(item => item.soundingId === id));
  const colorStyle = useUiStore((store) => store.soundingColorStyle);
  const temperature = useUiStore((store) => store.soundingLayout === "beta" ? store.units.temperature : "source");
  const mode = useSoundingStore((store) => store.mode);
  const parcelColumns = useSoundingStore((store) => store.parcelColumns);
  const hodograph = useSoundingStore((store) => store.hodograph);
  const cache = useQueryClient();
  const viewId = timeIndex === 0 ? id : `${id}:${String(timeIndex)}`;
  const state = useSoundingStore((store) => store.views[viewId] ?? INITIAL_VIEW);
  // A profile with its own Classic panels keeps them. Inheriting a default never creates a local edit.
  const chartOptions = useSoundingStore((store) => state.options.chart || state.options.panel ? state.options : store.chartOptions);
  const setView = useSoundingStore((store) => store.setView);
  const edits = state.history[state.cursor] ?? [];
  const request: ViewRequest = {
    ...(layout === "classic" ? chartOptions : {}), edits,
    ...(mode === "winter" ? { mode } : {}),
    ...(layout === "classic" && mode === "severe" && parcelColumns === "levels" ? { parcelColumns } : {}),
    ...(hodograph === undefined ? {} : { hodograph }),
    ...(reserveLocator ? { reserveLocator } : {}),
    ...(timeIndex === 0 ? {} : { timeIndex }),
  };
  const display = { choice, quality, style: colorStyle, layout, temperature };
  const viewContext = JSON.stringify([id, timeIndex, mode, display, parcelColumns, hodograph, reserveLocator]);
  const mutationKey = ["sounding-edit", id, timeIndex] as const;
  const pending = useIsMutating({ mutationKey }) > 0;
  const key = (view: ViewRequest, options = display) =>
    ["soundings", id, "view", timeIndex, options.choice, options.quality, options.style, view, options.layout,
      ...(options.layout === "beta" ? [options.temperature] : [])] as const;
  const render = async (view: ViewRequest, options: typeof display, signal?: AbortSignal) => {
    if (options.layout === "classic") return client.renderSoundingView(id, options.choice, options.quality, view, options.style);
    if (!summary) throw new Error("This sounding was closed.");
    const [renderer, plot] = await Promise.all([
      import("./beta/render"),
      cache.query({
        queryKey: ["soundings", id, "profile", timeIndex, view.edits],
        queryFn: ({ signal: profileSignal }) => client.getSoundingPlot(id, view, profileSignal),
        staleTime: Infinity, gcTime: 5 * 60_000,
      }),
    ]);
    signal?.throwIfAborted();
    return renderer.renderBeta(plot, { summary, view, ...options }, signal);
  };
  const image = useQuery({ ...BASE_QUERY_OPTIONS,
    queryKey: key(request), queryFn: ({ signal }) => render(request, display, signal),
    staleTime: Infinity, gcTime: 5 * 60_000,
    placeholderData: (previous, query) => query?.queryKey[1] === id && query.queryKey[3] === timeIndex && query.queryKey[8] === layout ? previous : undefined,
  });
  const edit = useMutation({
    mutationKey,
    onMutate: () => useSoundingStore.getState().views[viewId] ?? INITIAL_VIEW,
    mutationFn: (input: { view: ViewRequest; display: typeof display; context: string }) => {
      useUpdateStore.getState().noteSoundingWork();
      return render(input.view, input.display);
    },
    onSuccess: (result, input, original) => {
      const current = useSoundingStore.getState();
      if (!current.open.some((item) => item.soundingId === id) || (current.views[viewId] ?? INITIAL_VIEW) !== original) return;
      const resolved = { ...input.view, edits: result.edits };
      delete resolved.drag;
      cache.setQueryData(key(resolved, input.display), result);
      setView(viewId, appendEdit(original, result.edits));
    },
  });
  const { isError, isSuccess, reset, variables } = edit;
  useEffect(() => {
    if ((isError || isSuccess) && variables.context !== viewContext) reset();
  }, [isError, isSuccess, reset, variables, viewContext]);
  const editError = isError && variables.context === viewContext;
  return { image, edit: { ...edit, isError: editError, error: editError ? edit.error : null, variables: editError ? edit.variables.view : undefined, mutate: (view: ViewRequest) => { edit.mutate({ view, display, context: viewContext }); } }, state, edits, request,
    chartOptions,
    ready: image.isSuccess && !image.isPlaceholderData && !image.isFetching && !pending && !editError && image.data.image.size > 0,
    busy: image.isFetching || pending,
    update: (next: typeof state) => { edit.reset(); setView(viewId, next); },
  };
}
