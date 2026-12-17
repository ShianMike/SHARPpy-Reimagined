// @vitest-environment jsdom
import radar from "@contracts/public/map/radar.shrf?url&inline";
import { act, cleanup, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it } from "vitest";
import { createTransport } from "../../lib/backend/fixtureTransport";
import { useRadarFrame } from "../../map/mapQueries";
import { useAppStore } from "../../stores/appStore";
import { useLiveTrackingStore } from "../../stores/liveTrackingStore";
import { useMapStore } from "../../stores/mapStore";
import { renderWithBackend } from "../../test/backendHarness";
import { LiveTimeline } from "./LiveTimeline";

const savedApp = useAppStore.getState();
const savedMap = useMapStore.getState();
const savedLive = useLiveTrackingStore.getState();

function LiveRadarObserver() {
  useRadarFrame("base", true, null);
  return null;
}

beforeEach(() => {
  useAppStore.setState({ ...savedApp, activeWorkspace: "live" }, true);
  useMapStore.setState({ ...savedMap, view: "live" }, true);
  useLiveTrackingStore.setState({ ...savedLive, selectedTime: null }, true);
});

afterEach(() => {
  cleanup();
  useAppStore.setState(savedApp, true);
  useMapStore.setState(savedMap, true);
  useLiveTrackingStore.setState(savedLive, true);
});

it("tracks pending and failed live-following radar queries on the timeline", async () => {
  let resolveRadar: ((value: ArrayBuffer) => void) | undefined;
  const base = createTransport();
  const transport = {
    ...base,
    call: (command: Parameters<typeof base.call>[0], args?: Readonly<Record<string, unknown>>) => {
      if (command === "get_radar_frame") {
        return new Promise<ArrayBuffer>((resolve) => { resolveRadar = resolve; });
      }
      return base.call(command, args);
    },
  };

  renderWithBackend(<><LiveRadarObserver /><LiveTimeline /></>, transport);
  await waitFor(() => {
    expect(screen.getByRole("status", { name: "Live data status" }).textContent).toBe("Fetching live data…");
  });

  const buf = Uint8Array.from(atob(radar.split(",")[1] ?? ""), (c) => c.charCodeAt(0)).buffer;
  act(() => { resolveRadar?.(buf); });
  await waitFor(() => {
    expect(screen.getByRole("status", { name: "Live data status" }).textContent).toBe("Past 60 minutes · session cache cleared on exit");
  });

  cleanup();
  const baseErr = createTransport();
  const errTransport = {
    ...baseErr,
    call: (command: Parameters<typeof baseErr.call>[0], args?: Readonly<Record<string, unknown>>) =>
      command === "get_radar_frame" ? Promise.reject(new Error("radar down")) : baseErr.call(command, args),
  };
  renderWithBackend(<><LiveRadarObserver /><LiveTimeline /></>, errTransport);
  await waitFor(() => {
    expect(screen.getByRole("status", { name: "Live data status" }).textContent).toBe("1 layers unavailable · see Layers");
  });
});
