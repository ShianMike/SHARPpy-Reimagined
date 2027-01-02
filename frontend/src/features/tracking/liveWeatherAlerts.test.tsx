// @vitest-environment jsdom
import fixture from "@contracts/public/map/alerts.json";
import { act, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { createTransport } from "../../lib/backend/fixtureTransport";
import { mapKeys } from "../../lib/backend/queryOptions";
import { WeatherAlertStatus } from "../../map/controls/WeatherAlertStatus";
import { WeatherLegend } from "../../map/controls/WeatherLegend";
import type { SceneData } from "../../map/layers/registry";
import { usePanelScene } from "../../map/panelScene";
import type { MapRuntime } from "../../map/runtime/MapRuntime";
import { LIVE_MINUTE, liveTimestamp, useLiveTrackingStore } from "../../stores/liveTrackingStore";
import { useMapStore } from "../../stores/mapStore";
import { renderWithBackend } from "../../test/backendHarness";
import { LiveTimeline } from "./LiveTimeline";
import { trimLiveCache } from "./liveRequests";
import { setupLivePlaybackTests } from "./livePlaybackTestSetup";

setupLivePlaybackTests();
const start = Date.parse(fixture.validTime);
const next = liveTimestamp(start + LIVE_MINUTE);

function renderAlerts(refresh: () => Promise<unknown>, first = fixture) {
  vi.useFakeTimers(); vi.setSystemTime(start + 59_000);
  useLiveTrackingStore.getState().tick();
  const map = useMapStore.getState();
  map.setLayerVisible("radar", false);
  map.setLayerVisible("warnings", true);
  map.setLayerVisible("watches", true);
  const transport = createTransport(), original = transport.call.bind(transport);
  const calls = vi.spyOn(transport, "call").mockImplementation((command, args) => command === "get_weather_alerts"
    ? args?.validTime === fixture.validTime ? Promise.resolve(first) : refresh()
    : original(command, args));
  const scene: Partial<SceneData> = {};
  const runtime = { setScene: (patch: Partial<SceneData>) => { Object.assign(scene, patch); }, setStations: vi.fn() } as unknown as MapRuntime;
  function Panel() {
    const panel = usePanelScene(runtime, 0);
    return <output data-testid="issues">{panel.issues.map((issue) => issue.title).join(" ")}</output>;
  }
  const harness = renderWithBackend(<><Panel /><LiveTimeline /><WeatherAlertStatus kind="warning" />
    <WeatherLegend active={["warnings", "watches"]} panel={0} availabilities={new Set()} /></>, transport);
  return { ...harness, scene, calls };
}

it("keeps warnings and watches through the automatic minute tick until a verified empty snapshot arrives", async () => {
  let finish: () => void = () => undefined;
  const { view, queryClient, scene, calls } = renderAlerts(() => new Promise((resolve) => {
    finish = () => { resolve({ validTime: next, fetchedAt: next, alerts: [] }); };
  }));
  await act(async () => { await vi.advanceTimersByTimeAsync(0); });
  const first = scene.alerts;
  expect(first?.map((alert) => alert.kind)).toEqual(["warning", "watch"]);
  await act(async () => { await vi.advanceTimersByTimeAsync(1_000); });
  expect(calls.mock.calls.filter(([command, args]) => command === "get_weather_alerts" && args?.validTime === next)).toHaveLength(1);
  expect(scene.alerts).toBe(first);
  expect(scene.captureReady).toBe(false);
  expect(queryClient.getQueryData(mapKeys.alerts(next))).toBeUndefined();
  expect(screen.getByTestId("warning-shown").textContent).toContain("21Z");
  expect(screen.getByText("Tornado Watch")).toBeTruthy();
  await act(async () => { finish(); await vi.advanceTimersByTimeAsync(0); });
  expect(scene.alerts).toEqual([]);
  expect(screen.queryByText("Tornado Watch")).toBeNull();
  expect(screen.getByTestId("warning-shown").textContent).toContain("0 active warnings");
  await act(async () => { await vi.advanceTimersByTimeAsync(LIVE_MINUTE); });
  expect(scene.alerts).toEqual([]);
  view.unmount(); queryClient.clear();
});

it("excludes expired polygons and never substitutes live data for a missing history frame", async () => {
  const { view, queryClient, scene } = renderAlerts(() => new Promise(() => undefined), {
    ...fixture, alerts: fixture.alerts.map((alert) => alert.kind === "warning" ? { ...alert, expires: next } : alert),
  });
  await act(async () => { await vi.advanceTimersByTimeAsync(1_000); });
  expect(scene.alerts?.map((alert) => alert.kind)).toEqual(["watch"]);
  expect(screen.queryByText("Tornado Warning")).toBeNull();
  act(() => { useLiveTrackingStore.getState().selectTime(start - LIVE_MINUTE); });
  expect(scene.alerts).toBeNull();
  act(() => { useLiveTrackingStore.getState().selectTime(start); });
  expect(scene.alerts).toHaveLength(2);
  view.unmount(); queryClient.clear();
});

it("uses a late snapshot immediately when the next minute is still loading", async () => {
  let finish: () => void = () => undefined;
  const refresh = vi.fn().mockImplementationOnce(() => new Promise((resolve) => {
    finish = () => { resolve({ validTime: next, fetchedAt: next, alerts: [] }); };
  })).mockImplementation(() => new Promise(() => undefined));
  const { view, queryClient, scene } = renderAlerts(refresh);
  await act(async () => { await vi.advanceTimersByTimeAsync(0); });
  await act(async () => { await vi.advanceTimersByTimeAsync(1_000); });
  await act(async () => { await vi.advanceTimersByTimeAsync(LIVE_MINUTE); });
  expect(refresh).toHaveBeenCalledTimes(2);
  expect(scene.alerts).toHaveLength(2);
  await act(async () => { finish(); await vi.advanceTimersByTimeAsync(1); });
  expect(scene.alerts).toEqual([]);
  expect(screen.queryByText("Tornado Watch")).toBeNull();
  expect(queryClient.getQueryData(mapKeys.alerts(liveTimestamp(start + 2 * LIVE_MINUTE)))).toBeUndefined();
  view.unmount(); queryClient.clear();
});

it("protects the displayed fallback from eviction but drops it when the user clears history", async () => {
  const { view, queryClient, scene } = renderAlerts(() => new Promise(() => undefined));
  await act(async () => { await vi.advanceTimersByTimeAsync(0); });
  await act(async () => { await vi.advanceTimersByTimeAsync(1_000); });
  const key = mapKeys.alerts(fixture.validTime);
  act(() => { trimLiveCache(queryClient, 1); });
  expect(queryClient.getQueryData(key)).toBeDefined();
  expect(scene.alerts).toHaveLength(2);
  act(() => { queryClient.removeQueries({ queryKey: key, exact: true }); });
  expect(scene.alerts).toBeNull();
  expect(screen.queryByText("Tornado Watch")).toBeNull();
  view.unmount(); queryClient.clear();
});

it("shares unchanged boundaries across minutes without reusing old metadata or moved vertices", async () => {
  const update = structuredClone(fixture);
  update.validTime = update.fetchedAt = next;
  const warning = update.alerts[0], watch = update.alerts[1];
  const point = watch?.polygons[0]?.[0]?.[1];
  if (!warning || !watch || !point) throw new Error("missing warning/watch fixture");
  warning.office = "KNEW";
  point[0] = -94.25;
  update.alerts.reverse();
  const { view, queryClient, scene } = renderAlerts(() => Promise.resolve(update));
  await act(async () => { await vi.advanceTimersByTimeAsync(0); });
  const old = scene.alerts;
  expect(old).toHaveLength(2);
  await act(async () => { await vi.advanceTimersByTimeAsync(1_001); });
  expect(scene.alerts?.[1]?.office).toBe("KNEW");
  expect(scene.alerts?.[1]?.polygons).toBe(old?.[0]?.polygons);
  expect(scene.alerts?.[0]?.polygons).not.toBe(old?.[1]?.polygons);
  expect(scene.alerts?.[0]?.polygons[0]?.[0]?.[1]?.[0]).toBe(-94.25);
  expect(old?.[1]?.polygons[0]?.[0]?.[1]?.[0]).not.toBe(-94.25);
  view.unmount(); queryClient.clear();
});

it("labels the previous snapshot on failure and replaces it on the next successful refresh", async () => {
  vi.spyOn(console, "warn").mockImplementation(() => undefined);
  const recovered = liveTimestamp(start + 2 * LIVE_MINUTE);
  const refresh = vi.fn().mockRejectedValueOnce({ code: "OVERLAY_FETCH_FAILED", message: "NWS unavailable", retryable: false })
    .mockResolvedValue({ validTime: recovered, fetchedAt: recovered, alerts: fixture.alerts.slice(1) });
  const { view, queryClient, scene } = renderAlerts(refresh);
  await act(async () => { await vi.advanceTimersByTimeAsync(0); });
  await act(async () => { await vi.advanceTimersByTimeAsync(1_000); });
  await act(async () => { await vi.advanceTimersByTimeAsync(1); });
  expect(queryClient.getQueryState(mapKeys.alerts(next))?.status).toBe("error");
  expect(scene.alerts).toHaveLength(2);
  expect(scene.captureReady).toBe(false);
  expect(screen.getByTestId("issues").textContent).toContain("NWS update failed");
  expect(screen.getByTestId("warning-shown").textContent).toContain("1 warning shown");
  expect(screen.getByTestId("legend-watches").textContent).toContain("21Z");
  expect(queryClient.getQueryData(mapKeys.alerts(next))).toBeUndefined();
  await act(async () => { await vi.advanceTimersByTimeAsync(LIVE_MINUTE); });
  await act(async () => { await vi.advanceTimersByTimeAsync(1); });
  expect(scene.alerts?.map((alert) => alert.kind)).toEqual(["watch"]);
  expect(screen.getByTestId("issues").textContent).toBe("");
  expect(screen.queryByTestId("weather-alerts-error")).toBeNull();
  act(() => {
    useMapStore.getState().setLayerVisible("warnings", false);
    useMapStore.getState().setLayerVisible("watches", false);
  });
  expect(scene.alerts).toBeNull();
  view.unmount(); queryClient.clear();
});

it("does not cache or show an empty reply for a different minute as a current all-clear", async () => {
  vi.spyOn(console, "warn").mockImplementation(() => undefined);
  const { view, queryClient, scene } = renderAlerts(() => Promise.resolve({ ...fixture, alerts: [] }));
  await act(async () => { await vi.advanceTimersByTimeAsync(0); });
  await act(async () => { await vi.advanceTimersByTimeAsync(1_001); });
  expect(queryClient.getQueryState(mapKeys.alerts(next))?.status).toBe("error");
  expect(queryClient.getQueryData(mapKeys.alerts(next))).toBeUndefined();
  expect(scene.alerts).toHaveLength(2);
  expect(screen.getByTestId("issues").textContent).toContain("NWS update failed");
  view.unmount(); queryClient.clear();
});

it("stops showing old alerts after one NWS update cycle", async () => {
  const { view, queryClient, scene } = renderAlerts(() => new Promise(() => undefined));
  await act(async () => { await vi.advanceTimersByTimeAsync(0); });
  await act(async () => { await vi.advanceTimersByTimeAsync(1_000 + 4 * LIVE_MINUTE); });
  expect(scene.alerts).toHaveLength(2);
  await act(async () => { await vi.advanceTimersByTimeAsync(LIVE_MINUTE); });
  expect(scene.alerts).toBeNull();
  expect(screen.queryByTestId("warning-shown")).toBeNull();
  view.unmount(); queryClient.clear();
});
