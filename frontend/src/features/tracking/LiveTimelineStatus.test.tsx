// @vitest-environment jsdom
import radar from "@contracts/public/map/radar.shrf?url&inline";
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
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
    expect(screen.getByRole("status", { name: "Live data status" }).textContent).toBe("1 layer unavailable · see Layers");
  });
});

it("ignores disabled radar observers and returns to LIVE when stepping forward to now", async () => {
  const base = createTransport();
  const errTransport = {
    ...base,
    call: (command: Parameters<typeof base.call>[0], args?: Readonly<Record<string, unknown>>) =>
      command === "get_radar_frame" ? Promise.reject(new Error("radar down")) : base.call(command, args),
  };
  function Harness() {
    const [enabled, setEnabled] = useState(true);
    useRadarFrame("base", enabled, null);
    return <>
      <button type="button" onClick={() => { setEnabled(false); }}>Disable radar observer</button>
      <LiveTimeline />
    </>;
  }
  const rendered = renderWithBackend(<Harness />, errTransport);
  try {
    await waitFor(() => {
      expect(screen.getByRole("status", { name: "Live data status" }).textContent).toBe("1 layer unavailable · see Layers");
    });
    fireEvent.click(screen.getByRole("button", { name: "Disable radar observer" }));
    await waitFor(() => {
      expect(screen.getByRole("status", { name: "Live data status" }).textContent).toBe("Past 60 minutes · session cache cleared on exit");
    });
    const now = useLiveTrackingStore.getState().now;
    act(() => { useLiveTrackingStore.getState().selectTime(now - 60_000); });
    expect(screen.getByTestId("live-timeline").textContent).toContain("−1m");
    fireEvent.click(screen.getByRole("button", { name: "Next frame" }));
    expect(useLiveTrackingStore.getState().selectedTime).toBeNull();
    expect(screen.getByTestId("live-timeline").textContent).toContain("LIVE");
  } finally {
    rendered.view.unmount();
    rendered.queryClient.clear();
  }
});

it("keeps Go live available while choosing live playback settings", async () => {
  const { view, queryClient } = renderWithBackend(<LiveTimeline />, createTransport());
  try {
    fireEvent.change(screen.getByRole("slider", { name: "Live history" }), { target: { value: "-15" } });
    await userEvent.click(screen.getByRole("button", { name: /Playback settings,/ }));
    const panel = within(screen.getByRole("dialog", { name: "Playback settings" }));
    expect(panel.getByRole("switch", { name: "Loop animation" })).toBeTruthy();
    expect(panel.queryByRole("switch", { name: "Smooth playback" })).toBeNull();
    expect(panel.getAllByRole("radio")).toHaveLength(8);
    await userEvent.click(screen.getByRole("button", { name: "Live" }));
    expect(screen.queryByRole("dialog", { name: "Playback settings" })).toBeNull();
    expect(useLiveTrackingStore.getState().selectedTime).toBeNull();
  } finally { view.unmount(); queryClient.clear(); }
});

it("shows exact UTC minutes across midnight and distinguishes a pinned minute from following live", () => {
  const { view, queryClient } = renderWithBackend(<LiveTimeline />, createTransport());
  const midnight = Date.parse("2026-10-18T00:00:00Z");
  act(() => { useLiveTrackingStore.getState().tick(midnight); });
  const slider = screen.getByRole("slider", { name: "Live history" });
  const live = screen.getByRole("button", { name: "Live" });
  expect(slider.getAttribute("aria-valuetext")).toBe("Live · 10-18 00:00Z");
  act(() => { useLiveTrackingStore.getState().selectTime(midnight); });
  expect(slider.getAttribute("aria-valuetext")).toBe("Current minute · 10-18 00:00Z");
  expect(live.getAttribute("aria-pressed")).toBe("false");
  fireEvent.change(slider, { target: { value: "-1" } });
  expect(slider.getAttribute("aria-valuetext")).toBe("1 minute ago · 10-17 23:59Z");
  fireEvent.change(slider, { target: { value: "-60" } });
  expect(slider.getAttribute("aria-valuetext")).toBe("60 minutes ago · 10-17 23:00Z");
  fireEvent.click(live);
  expect(live.getAttribute("aria-pressed")).toBe("true");
  expect((slider as HTMLInputElement).value).toBe("0");
  view.unmount(); queryClient.clear();
});
