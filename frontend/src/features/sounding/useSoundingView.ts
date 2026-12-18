import { useEffect } from "react";
import { useIsMutating, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useBackendClient } from "../../lib/backend/BackendProvider";
import { BASE_QUERY_OPTIONS } from "../../lib/backend/queryOptions";
import { useSoundingStore } from "../../stores/soundingStore";
import { useUpdateStore } from "../../stores/updateStore";
import { useUiStore } from "../../stores/uiStore";
import type { ImageMode, RenderChoice, SoundingColorStyle } from "../../types/soundings";
import type { ViewRequest } from "../../types/soundingView";
import { appendEdit, INITIAL_VIEW } from "./viewHistory";

export function useSoundingView(id: string, choice: RenderChoice, quality: ImageMode, timeIndex = 0, reserveLocator = false) {
  const client = useBackendClient();
  const colorStyle = useUiStore((store) => store.soundingColorStyle);
  const mode = useSoundingStore((store) => store.mode);
  const parcelColumns = useSoundingStore((store) => store.parcelColumns);
  const hodograph = useSoundingStore((store) => store.hodograph);
  const cache = useQueryClient();
  const viewId = timeIndex === 0 ? id : `${id}:${String(timeIndex)}`;
  const state = useSoundingStore((store) => store.views[viewId] ?? INITIAL_VIEW);
  const setView = useSoundingStore((store) => store.setView);
  const edits = state.history[state.cursor] ?? [];
  const request: ViewRequest = {
    ...state.options, edits,
    ...(mode === "winter" ? { mode } : {}),
    ...(mode === "severe" && parcelColumns === "levels" ? { parcelColumns } : {}),
    ...(hodograph === undefined ? {} : { hodograph }),
    ...(reserveLocator ? { reserveLocator } : {}),
    ...(timeIndex === 0 ? {} : { timeIndex }),
  };
  const viewContext = JSON.stringify([id, timeIndex, mode, choice, quality, colorStyle, parcelColumns, hodograph, reserveLocator]);
  const mutationKey = ["sounding-edit", id, timeIndex] as const;
  const pending = useIsMutating({ mutationKey }) > 0;
  const key = (view: ViewRequest, ascent = choice, imageQuality = quality, style = colorStyle) =>
    ["soundings", id, "view", timeIndex, ascent, imageQuality, style, view] as const;
  const image = useQuery({ ...BASE_QUERY_OPTIONS,
    queryKey: key(request), queryFn: () => client.renderSoundingView(id, choice, quality, request, colorStyle),
    staleTime: Infinity, gcTime: 5 * 60_000,
    placeholderData: (previous, query) => query?.queryKey[1] === id && query.queryKey[3] === timeIndex ? previous : undefined,
  });
  const edit = useMutation({
    mutationKey,
    onMutate: () => useSoundingStore.getState().views[viewId] ?? INITIAL_VIEW,
    mutationFn: (input: { view: ViewRequest; choice: RenderChoice; quality: ImageMode; style: SoundingColorStyle; context: string }) => {
      useUpdateStore.getState().noteSoundingWork();
      return client.renderSoundingView(id, input.choice, input.quality, input.view, input.style);
    },
    onSuccess: (result, input, original) => {
      const current = useSoundingStore.getState();
      if (!current.open.some((item) => item.soundingId === id) || (current.views[viewId] ?? INITIAL_VIEW) !== original) return;
      const resolved = { ...input.view, edits: result.edits };
      delete resolved.drag;
      cache.setQueryData(key(resolved, input.choice, input.quality, input.style), result);
      setView(viewId, appendEdit(original, result.edits));
    },
  });
  const { isError, isSuccess, reset, variables } = edit;
  useEffect(() => {
    if ((isError || isSuccess) && variables.context !== viewContext) reset();
  }, [isError, isSuccess, reset, variables, viewContext]);
  const editError = isError && variables.context === viewContext;
  return { image, edit: { ...edit, isError: editError, error: editError ? edit.error : null, variables: editError ? edit.variables.view : undefined, mutate: (view: ViewRequest) => { edit.mutate({ view, choice, quality, style: colorStyle, context: viewContext }); } }, state, edits, request,
    ready: image.isSuccess && !image.isPlaceholderData && !image.isFetching && !pending && !editError && image.data.image.size > 0,
    busy: image.isFetching || pending,
    update: (next: typeof state) => { edit.reset(); setView(viewId, next); },
  };
}
