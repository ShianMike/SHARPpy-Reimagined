// @vitest-environment jsdom
import viewExample from "@contracts/public/soundings/view.example.json";
import summaryExample from "@contracts/public/soundings/summary.example.json";
import { QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, expect, it } from "vitest";
import { BackendClient } from "../../lib/backend/client";
import { BackendProvider } from "../../lib/backend/BackendProvider";
import { createTransport } from "../../lib/backend/fixtureTransport";
import { createQueryClient } from "../../lib/backend/queryOptions";
import { parseSoundingSummary } from "../../lib/contracts/soundings";
import { useSoundingStore } from "../../stores/soundingStore";
import { useUiStore } from "../../stores/uiStore";
import { useSoundingView } from "./useSoundingView";
import { INITIAL_VIEW } from "./viewHistory";

afterEach(() => { cleanup(); useSoundingStore.setState(useSoundingStore.getInitialState(), true); useUiStore.setState({ soundingColorStyle: "standard" }); });

it("requests a separate winter image while retaining edits, selected panels and time", async () => {
  const store = useSoundingStore.getState();
  store.add({ ...parseSoundingSummary(summaryExample), soundingId: "winter-profile" });
  const edits = [{ index: 0, values: { tmpc: -2 } }];
  store.setView("winter-profile:1", { history: [[], edits], cursor: 1, options: { chart: "srw", panel: "FIRE" } });
  const cache = createQueryClient(), base = createTransport();
  const requests: unknown[] = [];
  const client = new BackendClient({ ...base, call: (command, args) => {
    if (command !== "render_sounding_view") return base.call(command, args);
    requests.push(args?.view);
    return Promise.resolve({ ...viewExample, edits, width: 4480, height: 2912,
      image: btoa(String.fromCharCode(137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13)) });
  } });
  const wrapper = ({ children }: { children: ReactNode }) => <QueryClientProvider client={cache}><BackendProvider client={client}>{children}</BackendProvider></QueryClientProvider>;
  const hook = renderHook(() => useSoundingView("winter-profile", "MU", "uhd", 1), { wrapper });
  await waitFor(() => { expect(hook.result.current.ready).toBe(true); });
  act(() => { store.setMode("winter"); });
  await waitFor(() => { expect(hook.result.current.ready).toBe(true); expect(requests.at(-1)).toEqual({ edits, chart: "srw", panel: "FIRE", timeIndex: 1, mode: "winter" }); });
  expect(useSoundingStore.getState().views["winter-profile:1"]?.cursor).toBe(1);
  act(() => { store.setMode("severe"); });
  await waitFor(() => { expect(hook.result.current.ready).toBe(true); expect(hook.result.current.request.mode).toBeUndefined(); });
  expect(requests).toHaveLength(2);
  expect(hook.result.current.state.options).toEqual({ chart: "srw", panel: "FIRE" });
  hook.unmount(); cache.clear();
});

it("redraws each palette and keeps an in-flight edit with the palette it requested", async () => {
  useSoundingStore.getState().add({ ...parseSoundingSummary(summaryExample), soundingId: "profile" });
  const cache = createQueryClient(), base = createTransport();
  const calls: { colorStyle: unknown; edits: unknown[] }[] = [];
  const png = btoa(String.fromCharCode(137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13));
  let finish: (value: unknown) => void = () => undefined;
  const client = new BackendClient({ ...base, call: (command, args) => {
    if (command !== "render_sounding_view") return base.call(command, args);
    const view = args?.view as { edits: unknown[] };
    calls.push({ colorStyle: args?.colorStyle, edits: view.edits });
    const response = { ...viewExample, width: 3260, height: 2198, edits: view.edits, image: png };
    return view.edits.length > 0 && args?.colorStyle === "inverted" ? new Promise((resolve) => { finish = resolve; }) : Promise.resolve(response);
  } });
  const wrapper = ({ children }: { children: ReactNode }) => <QueryClientProvider client={cache}><BackendProvider client={client}>{children}</BackendProvider></QueryClientProvider>;
  const hook = renderHook(() => useSoundingView("profile", "MU", "uhd"), { wrapper });
  await waitFor(() => { expect(hook.result.current.ready).toBe(true); });
  expect(calls.at(-1)?.colorStyle).toBe("standard");
  act(() => { useUiStore.getState().setSoundingColorStyle("inverted"); });
  await waitFor(() => { expect(hook.result.current.ready).toBe(true); expect(calls.at(-1)?.colorStyle).toBe("inverted"); });
  const edits = [{ index: 0, values: { tmpc: 35 } }];
  act(() => { hook.result.current.edit.mutate({ edits }); });
  await waitFor(() => { expect(cache.isMutating()).toBe(1); expect(calls.at(-1)).toEqual({ colorStyle: "inverted", edits }); });
  act(() => { useUiStore.getState().setSoundingColorStyle("protanopia"); });
  await waitFor(() => { expect(calls.at(-1)).toEqual({ colorStyle: "protanopia", edits: [] }); });
  act(() => { finish({ ...viewExample, width: 3260, height: 2198, edits, image: png }); });
  await waitFor(() => { expect(hook.result.current.ready).toBe(true); expect(calls.at(-1)).toEqual({ colorStyle: "protanopia", edits }); });
  expect(useSoundingStore.getState().views.profile?.history.at(-1)).toEqual(edits);
  expect(cache.getQueryData(["soundings", "profile", "view", 0, "MU", "uhd", "inverted", { edits }])).toBeDefined();
  hook.unmount(); cache.clear();
});

it.each([false, true])("retains pending edit ownership after remount and ignores a replaced view (%s)", async (replaceView) => {
  const store = useSoundingStore.getState();
  store.add({ ...parseSoundingSummary(summaryExample), soundingId: "profile" });
  const cache = createQueryClient(), base = createTransport();
  const response = { ...viewExample, width: 3260, height: 2198, image: btoa(String.fromCharCode(137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13)) };
  let finish: (value: unknown) => void = () => undefined;
  const client = new BackendClient({ ...base, call: (command, args) => command === "render_sounding_view"
    ? (args?.view as { edits: unknown[] }).edits.length > 0 ? new Promise((resolve) => { finish = resolve; }) : Promise.resolve(response)
    : base.call(command, args) });
  const wrapper = ({ children }: { children: ReactNode }) => <QueryClientProvider client={cache}><BackendProvider client={client}>{children}</BackendProvider></QueryClientProvider>;
  const first = renderHook(() => useSoundingView("profile", "MU", "uhd"), { wrapper });
  await waitFor(() => { expect(first.result.current.image.isSuccess).toBe(true); });
  act(() => { first.result.current.edit.mutate({ edits: [{ index: 0, values: { tmpc: 35 } }] }); });
  await waitFor(() => { expect(cache.isMutating()).toBe(1); });
  first.unmount();
  const next = renderHook(() => useSoundingView("profile", "MU", "uhd"), { wrapper });
  await waitFor(() => { expect(next.result.current.image.isSuccess).toBe(true); });
  expect(next.result.current.busy).toBe(true);
  if (replaceView) act(() => { store.setView("profile", { ...INITIAL_VIEW, options: { chart: "srw" } }); });
  act(() => { finish({ ...response, edits: [{ index: 0, values: { tmpc: 35 } }] }); });
  await waitFor(() => { expect(cache.isMutating()).toBe(0); });
  const view = useSoundingStore.getState().views.profile;
  if (replaceView) expect(view).toEqual({ ...INITIAL_VIEW, options: { chart: "srw" } });
  else expect(view?.history.at(-1)).toEqual([{ index: 0, values: { tmpc: 35 } }]);
  next.unmount(); cache.clear();
});

it("clears settled edit failure when the view context changes", async () => {
  const store = useSoundingStore.getState();
  store.add({ ...parseSoundingSummary(summaryExample), soundingId: "profile" });
  const cache = createQueryClient(), base = createTransport();
  const response = { ...viewExample, width: 3260, height: 2198, image: btoa(String.fromCharCode(137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13)) };
  const client = new BackendClient({ ...base, call: (command, args) => command === "render_sounding_view"
    ? ((args?.view as { edits: unknown[] }).edits.length > 0 ? Promise.reject(new Error("boom")) : Promise.resolve(response))
    : base.call(command, args) });
  const wrapper = ({ children }: { children: ReactNode }) => <QueryClientProvider client={cache}><BackendProvider client={client}>{children}</BackendProvider></QueryClientProvider>;
  const hook = renderHook(({ timeIndex }: { timeIndex: number }) => useSoundingView("profile", "MU", "uhd", timeIndex), { initialProps: { timeIndex: 0 }, wrapper });
  await waitFor(() => { expect(hook.result.current.ready).toBe(true); });
  act(() => { hook.result.current.edit.mutate({ edits: [{ index: 0, values: { tmpc: 35 } }] }); });
  await waitFor(() => { expect(hook.result.current.edit.isError).toBe(true); expect(hook.result.current.edit.error).not.toBeNull(); });
  expect(hook.result.current.ready).toBe(false);
  act(() => { store.setMode("winter"); });
  expect(hook.result.current.edit.isError).toBe(false);
  expect(hook.result.current.edit.error).toBeNull();
  await waitFor(() => { expect(hook.result.current.ready).toBe(true); });
  act(() => { store.setMode("severe"); });
  await waitFor(() => { expect(hook.result.current.edit.isError).toBe(false); expect(hook.result.current.edit.error).toBeNull(); expect(hook.result.current.ready).toBe(true); });
  act(() => { hook.result.current.edit.mutate({ edits: [{ index: 0, values: { tmpc: 34 } }] }); });
  await waitFor(() => { expect(hook.result.current.edit.isError).toBe(true); expect(hook.result.current.edit.error).not.toBeNull(); });
  hook.rerender({ timeIndex: 1 });
  expect(hook.result.current.edit.isError).toBe(false);
  expect(hook.result.current.edit.error).toBeNull();
  await waitFor(() => { expect(hook.result.current.ready).toBe(true); });
  hook.unmount(); cache.clear();
});

it("does not leak succeeded edit variables across view context changes", async () => {
  const store = useSoundingStore.getState();
  store.add({ ...parseSoundingSummary(summaryExample), soundingId: "profile" });
  const cache = createQueryClient(), base = createTransport();
  const img = { ...viewExample, width: 3260, height: 2198, image: btoa(String.fromCharCode(137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13)) };
  const client = new BackendClient({ ...base, call: (command, args) => {
    if (command !== "render_sounding_view") return base.call(command, args);
    const view = args?.view as { mode?: string };
    return view.mode === "winter" ? Promise.reject(new Error("winter render failed")) : Promise.resolve(img);
  } });
  const wrapper = ({ children }: { children: ReactNode }) => <QueryClientProvider client={cache}><BackendProvider client={client}>{children}</BackendProvider></QueryClientProvider>;
  const hook = renderHook(() => useSoundingView("profile", "MU", "uhd"), { wrapper });
  await waitFor(() => { expect(hook.result.current.ready).toBe(true); });
  act(() => { hook.result.current.edit.mutate({ edits: [{ index: 0, values: { tmpc: 32 } }] }); });
  await waitFor(() => { expect(useSoundingStore.getState().views.profile?.history).toHaveLength(2); });
  act(() => { store.setMode("winter"); });
  await waitFor(() => { expect(hook.result.current.image.isError).toBe(true); });
  expect(hook.result.current.edit.variables).toBeUndefined();
  hook.unmount(); cache.clear();
});
