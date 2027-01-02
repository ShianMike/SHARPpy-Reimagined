// @vitest-environment jsdom
import satellite from "@contracts/public/map/satellite.shrf?url&inline";
import { act, fireEvent, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { createTransport } from "../../lib/backend/fixtureTransport";
import { mapKeys } from "../../lib/backend/queryOptions";
import { encodeShrf, parseShrf } from "../../lib/contracts/frames";
import type { SceneData } from "../../map/layers/registry";
import { usePanelScene } from "../../map/panelScene";
import { cachedPng } from "../../map/pngImages";
import type { MapRuntime } from "../../map/runtime/MapRuntime";
import { FRAME_INTERVAL_MS } from "../../map/usePlayback";
import { LIVE_MINUTE, liveTimestamp, useLiveTrackingStore } from "../../stores/liveTrackingStore";
import { useMapStore } from "../../stores/mapStore";
import { useUiStore } from "../../stores/uiStore";
import { renderWithBackend } from "../../test/backendHarness";
import type { SatelliteFrame } from "../../types/map";
import { LiveTimeline } from "./LiveTimeline";
import { trimLiveCache } from "./liveRequests";
import { now, setupLivePlaybackTests } from "./livePlaybackTestSetup";

setupLivePlaybackTests();
const raw = parseShrf(Uint8Array.from(atob(satellite.split(",")[1] ?? ""), (c) => c.charCodeAt(0)).buffer);
const time = (minutes: number) => liveTimestamp(now + minutes * LIVE_MINUTE);
const scan = (requestedTime: string, validTime: string, body = raw.body) =>
  encodeShrf({ ...raw.header, requestedTime, validTime }, body);
async function advance(ms = 0) {
  if (ms > 0) await act(async () => { await vi.advanceTimersByTimeAsync(ms); });
  // The new minute subscribes during React's commit. Flush its query notification separately.
  await act(async () => { await vi.advanceTimersByTimeAsync(1); });
}

function renderSatellite(reply: (requested: string) => Promise<ArrayBuffer>, selected: number | null = null) {
  vi.useFakeTimers();
  vi.setSystemTime(selected === null ? now + 59_000 : now);
  useLiveTrackingStore.getState().selectTime(selected);
  const map = useMapStore.getState();
  map.setLayerVisible("radar", false);
  map.setLayerVisible("satellite", true);
  const transport = createTransport(), original = transport.call.bind(transport);
  const requests = vi.fn(reply);
  vi.spyOn(transport, "call").mockImplementation((command, args) => command === "get_satellite_frame"
    ? requests(String(args?.validTime)) : original(command, args));
  const scene: Partial<SceneData> = {};
  const submissions: SceneData["satellite"][] = [];
  const runtime = {
    setScene: (patch: Partial<SceneData>) => {
      Object.assign(scene, patch);
      if (patch.satellite !== undefined) submissions.push(patch.satellite);
    },
    setStations: vi.fn(),
  } as unknown as MapRuntime;
  function Panel() {
    const panel = usePanelScene(runtime, 0);
    const issue = panel.issues.find(({ layer }) => layer === "satellite");
    return <><output data-testid="retained">{panel.retainedSatelliteTime}</output>
      {issue && <button onClick={issue.retry}>{issue.detail}</button>}</>;
  }
  const harness = renderWithBackend(<><Panel /><LiveTimeline /></>, transport);
  return { ...harness, requests, scene, submissions };
}

it("keeps the last real GOES scan through the minute request, cache pressure and decoding", async () => {
  let reply: (frame: ArrayBuffer) => void = () => undefined;
  let finish: (image: { width: number; height: number }) => void = () => undefined;
  // Dimensions alone simulate an over-budget bitmap without allocating pixels.
  const first = { width: 16_384, height: 16_384 }, second = { width: 3, height: 3 };
  const decode = vi.fn().mockResolvedValueOnce(first).mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
  vi.stubGlobal("createImageBitmap", decode);
  const { scene, submissions, requests, queryClient } = renderSatellite((requested) => requested === time(0)
    ? Promise.resolve(scan(requested, time(-12))) : new Promise((resolve) => { reply = resolve; }));
  await advance();
  const original = queryClient.getQueryData<SatelliteFrame>(mapKeys.satellite("infrared", time(0)));
  if (!original) throw new Error("Missing initial satellite request");
  const raster = scene.satellite;
  expect(scene.satellite?.image).toBe(first);
  expect(scene.captureReady).toBe(true);
  submissions.length = 0;
  await advance(1_000);
  act(() => { trimLiveCache(queryClient, 1); });
  expect(requests.mock.calls).toEqual([[time(0)], [time(1)]]);
  expect(queryClient.getQueryData(mapKeys.satellite("infrared", time(1)))).toBeUndefined();
  expect(scene.satellite).toBe(raster);
  expect(cachedPng(original.png)).toBe(first);
  expect(scene.satellite?.image).toBe(first);
  expect(scene.captureReady).toBe(false);
  expect(screen.getByTestId("retained").textContent).toBe(time(-12));
  reply(scan(time(1), time(-2)));
  await advance();
  expect(decode).toHaveBeenCalledTimes(2);
  expect(cachedPng(original.png)).toBe(first);
  expect(scene.satellite?.image).toBe(first);
  expect(scene.captureReady).toBe(false);
  expect(screen.getByTestId("retained").textContent).toBe(time(-12));
  finish(second);
  await advance();
  expect(scene.satellite?.image).toBe(second);
  expect(cachedPng(original.png)).toBeUndefined();
  expect(scene.captureReady).toBe(true);
  expect(screen.getByTestId("retained").textContent).toBe("");
  expect(submissions).not.toContain(null);
});

it.each(["request", "decode"])("dates a retained scan after a %s failure and recovers on retry", async (failure) => {
  vi.spyOn(console, "warn").mockImplementation(() => undefined);
  const first = { width: 2, height: 2 }, second = { width: 3, height: 3 };
  const decode = vi.fn().mockResolvedValueOnce(first);
  if (failure === "decode") decode.mockRejectedValueOnce(new Error("Corrupt PNG"));
  vi.stubGlobal("createImageBitmap", decode.mockResolvedValue(second));
  let fail = true;
  const { scene, submissions } = renderSatellite((requested) => {
    if (requested === time(0)) return Promise.resolve(scan(requested, time(-12)));
    if (fail && failure === "request") return Promise.reject(new Error("Offline"));
    return Promise.resolve(scan(requested, time(-2)));
  });
  await advance();
  submissions.length = 0;
  await advance(1_000);
  expect(scene.satellite?.image).toBe(first);
  expect(screen.queryByRole("button", { name: /Showing.*07:48Z/u })).toBeTruthy();
  expect(scene.captureReady).toBe(false);
  fail = false;
  fireEvent.click(screen.getByRole("button", { name: /Showing/u }));
  await advance();
  expect(scene.satellite?.image).toBe(second);
  expect(scene.captureReady).toBe(true);
  expect(submissions).not.toContain(null);
});

it("expires at the actual scan's 20-minute limit even if a newer request repeated that scan", async () => {
  const { scene } = renderSatellite((requested) => requested === time(2)
    ? new Promise(() => undefined) : Promise.resolve(scan(requested, time(-18))));
  await advance();
  await advance(1_000);
  expect(scene.satellite).toBeTruthy();
  await advance(LIVE_MINUTE);
  expect(screen.getByTestId("retained").textContent).toBe(time(-18));
  expect(scene.satellite).toBeTruthy();
  await advance(LIVE_MINUTE);
  expect(scene.satellite).toBeNull();
  expect(scene.captureReady).toBe(false);
  expect(screen.getByTestId("retained").textContent).toBe("");
});

it.each(["channel", "hide", "scrub"])("forgets a retained image after a %s change, even on returning to live", async (change) => {
  const { scene } = renderSatellite((requested) => requested === time(0)
    ? Promise.resolve(scan(requested, time(-8))) : new Promise(() => undefined));
  await advance();
  await advance(1_000);
  expect(scene.satellite).toBeTruthy();
  const map = useMapStore.getState(), clock = useLiveTrackingStore.getState();
  const changeSelection = (reset: boolean) => {
    if (change === "channel") map.setSatelliteChannel(reset ? "infrared" : "visible");
    if (change === "hide") map.setLayerVisible("satellite", reset);
    if (change === "scrub") clock.selectTime(reset ? null : now - LIVE_MINUTE);
  };
  act(() => { changeSelection(false); });
  expect(scene.satellite).toBeNull();
  act(() => { changeSelection(true); });
  expect(scene.satellite).toBeNull();
  expect(screen.getByTestId("retained").textContent).toBe("");
});

it("shares identical PNGs across requested minutes without losing provenance or ignoring corrected pixels", async () => {
  const corrected = raw.body.slice();
  corrected[corrected.length - 1] = 1;
  const { scene, queryClient } = renderSatellite((requested) =>
    Promise.resolve(scan(requested, time(-3), requested === time(2) ? corrected : raw.body)));
  await advance();
  const frame = (minute: number) => queryClient.getQueryData<SatelliteFrame>(mapKeys.satellite("infrared", time(minute)));
  const first = frame(0);
  await advance(1_000);
  expect(frame(1)?.requestedTime).toBe(time(1));
  expect(frame(1)?.png).toBe(first?.png);
  expect(createImageBitmap).toHaveBeenCalledTimes(1);
  expect(scene.captureReady).toBe(true);
  act(() => { trimLiveCache(queryClient, raw.body.byteLength); });
  expect(frame(0)).toBe(first);
  await advance(LIVE_MINUTE);
  expect(frame(2)?.png).not.toBe(first?.png);
  expect(createImageBitmap).toHaveBeenCalledTimes(2);
});

it("hands off the prepared GOES bitmap once and never carries imagery backwards on loop wrap", async () => {
  vi.spyOn(console, "warn").mockImplementation(() => undefined);
  useUiStore.setState({ loop: true });
  const { scene, requests } = renderSatellite((requested) => {
    if (requested === time(-60)) return Promise.reject(new Error("Missing historical scan"));
    return Promise.resolve(scan(requested, requested));
  }, now - 5 * LIVE_MINUTE);
  await advance();
  fireEvent.click(screen.getByRole("button", { name: "Play" }));
  await advance(FRAME_INTERVAL_MS);
  expect(useLiveTrackingStore.getState().selectedTime).toBe(now);
  expect(scene.satellite).toBeTruthy();
  expect(scene.captureReady).toBe(true);
  expect(requests.mock.calls.filter(([requested]) => requested === time(0))).toHaveLength(1);
  expect(createImageBitmap).toHaveBeenCalledTimes(2);
  await advance(FRAME_INTERVAL_MS);
  expect(useLiveTrackingStore.getState().selectedTime).toBe(now - 60 * LIVE_MINUTE);
  expect(scene.satellite).toBeNull();
  expect(scene.captureReady).toBe(false);
  expect(requests.mock.calls.filter(([requested]) => requested === time(-60))).toHaveLength(1);
});

it("retains the dated scan on a failed forward playback step and clears it on a manual step", async () => {
  vi.spyOn(console, "warn").mockImplementation(() => undefined);
  const { scene, requests } = renderSatellite((requested) => {
    if (requested === time(-15)) return Promise.reject(new Error("Temporary failure"));
    if (requested === time(-20)) return Promise.resolve(scan(requested, time(-22)));
    return new Promise(() => undefined);
  }, now - 20 * LIVE_MINUTE);
  await advance();
  const first = scene.satellite?.image;
  expect(first).toBeDefined();
  fireEvent.click(screen.getByRole("button", { name: "Play" }));
  await advance(FRAME_INTERVAL_MS);
  expect(useLiveTrackingStore.getState().selectedTime).toBe(now - 15 * LIVE_MINUTE);
  expect(scene.satellite?.image).toBe(first);
  expect(scene.captureReady).toBe(false);
  expect(screen.getByTestId("retained").textContent).toBe(time(-22));
  expect(requests.mock.calls.filter(([requested]) => requested === time(-15))).toHaveLength(1);
  fireEvent.click(screen.getByRole("button", { name: "Next frame" }));
  expect(scene.satellite).toBeNull();
  expect(screen.getByTestId("retained").textContent).toBe("");
});

it("blocks capture during a same-minute refetch and ignores a superseded decode", async () => {
  const first = { width: 2, height: 2 }, last = { width: 4, height: 4 };
  let resolve: (value: ArrayBuffer) => void = () => undefined;
  let finish: (value: typeof first) => void = () => undefined;
  const decode = vi.fn().mockResolvedValueOnce(first)
    .mockImplementationOnce(() => new Promise((done) => { finish = done; })).mockResolvedValue(last);
  vi.stubGlobal("createImageBitmap", decode);
  let calls = 0;
  const { scene, queryClient } = renderSatellite((requested) => ++calls === 2
    ? new Promise((done) => { resolve = done; }) : Promise.resolve(scan(requested, calls === 1 ? time(-9) : time(1))));
  await advance();
  act(() => { void queryClient.refetchQueries({ queryKey: mapKeys.satellite("infrared", time(0)), exact: true }); });
  await advance();
  expect(scene.satellite?.image).toBe(first);
  expect(scene.captureReady).toBe(false);
  expect(screen.getByTestId("retained").textContent).toBe(time(-9));
  resolve(scan(time(0), time(-4)));
  await advance();
  expect(decode).toHaveBeenCalledTimes(2);
  await advance(1_000);
  expect(scene.satellite?.image).toBe(last);
  finish({ width: 3, height: 3 });
  await advance();
  expect(scene.satellite?.image).toBe(last);
  expect(scene.captureReady).toBe(true);
});
