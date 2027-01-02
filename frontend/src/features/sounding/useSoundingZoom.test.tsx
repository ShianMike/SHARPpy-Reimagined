// @vitest-environment jsdom
import viewExample from "@contracts/public/soundings/view.example.json";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { applyPreferences, createPreferencesRepository, startPreferenceSync } from "../../stores/preferences";
import { useSoundingStore } from "../../stores/soundingStore";
import { ZoomActions } from "./SoundingViewControls";
import { useSoundingZoom } from "./useSoundingZoom";

const chart = { ...viewExample, image: new Blob(), width: 4000, height: 2400, edits: [], options: [] };
const clearInspection = () => undefined;
let width: number, height: number, notifyResize: () => void;

function Viewer({ compact = false }) {
  const { viewport, frame, scale, ratio, fitted, fitWidth, zoomTo, onFit, fitPlot } = useSoundingZoom(chart, compact, clearInspection);
  return <>
    <ZoomActions scale={scale} ratio={ratio} fitted={fitted} fitWidth={fitWidth} onZoom={zoomTo} onFit={onFit} />
    {compact && <button type="button" onClick={fitPlot}>Fit Skew-T</button>}
    <div ref={viewport} data-testid="viewport">
      <div ref={frame} data-testid="frame" style={{ width: chart.width * scale, height: chart.height * scale }} />
    </div>
  </>;
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal("devicePixelRatio", 1);
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockImplementation(() => width);
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockImplementation(() => height);
  vi.stubGlobal("ResizeObserver", class {
    constructor(private readonly callback: () => void) {}
    observe() { notifyResize = this.callback; }
    disconnect() {}
  });
});

afterEach(() => {
  cleanup();
  useSoundingStore.setState(useSoundingStore.getInitialState(), true);
  localStorage.clear();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

function resize(w: number, h: number) {
  width = w;
  height = h;
  act(() => { notifyResize(); vi.advanceTimersToNextFrame(); });
}

const button = (name: string) => screen.getByRole("button", { name });

it.each([
  { from: 2, to: 1, viewportWidth: 2024, zoom: 1.25 },
  { from: 1, to: 2, viewportWidth: 424, zoom: 0.125 },
])("restores manual zoom $zoom across a remount from DPR $from to $to", ({ from, to, viewportWidth, zoom }) => {
  width = viewportWidth;
  height = 624;
  vi.stubGlobal("devicePixelRatio", from);
  const repository = createPreferencesRepository(() => localStorage);
  const first = render(<Viewer />);
  const stop = startPreferenceSync(repository);
  fireEvent.click(button("Zoom in"));
  stop();
  first.unmount();
  const saved = repository.load();
  expect(saved.sounding?.zoom).toBe(zoom);

  useSoundingStore.setState(useSoundingStore.getInitialState(), true);
  applyPreferences(saved);
  vi.stubGlobal("devicePixelRatio", to);
  render(<Viewer />);
  expect(parseFloat(screen.getByTestId("frame").style.width)).toBeCloseTo(chart.width * zoom / to);
  expect(button("Fit sounding to width").getAttribute("aria-pressed")).toBe("false");
});

it("keeps the whole chart fitted when the limiting dimension changes", () => {
  width = 1224;
  height = 624;
  render(<Viewer />);
  const frame = screen.getByTestId("frame");
  fireEvent.click(button("Fit sounding to view"));
  expect([frame.style.width, frame.style.height]).toEqual(["1000px", "600px"]);
  resize(824, 984);
  expect([frame.style.width, frame.style.height]).toEqual(["800px", "480px"]);
  expect(button("Fit sounding to view").getAttribute("aria-pressed")).toBe("true");
  expect(useSoundingStore.getState().zoom).toBe("all");
});

it("refits the Skew-T bounds in compact view after rotation and returns to the whole chart", () => {
  width = 320;
  height = 520;
  render(<Viewer compact />);
  const viewport = screen.getByTestId("viewport");
  const frame = screen.getByTestId("frame");
  vi.spyOn(frame, "getBoundingClientRect").mockImplementation(() => new DOMRect(
    -viewport.scrollLeft, -viewport.scrollTop, parseFloat(frame.style.width), parseFloat(frame.style.height),
  ));
  const { left, right, top, bottom } = chart.inspection.bounds;
  fireEvent.click(button("Fit Skew-T"));
  const rect = frame.getBoundingClientRect();
  expect(rect.width * (right - left)).toBeCloseTo(0.94 * width);
  expect(rect.left + rect.width * (left + right) / 2).toBeCloseTo(width / 2);
  resize(520, 240);
  expect(parseFloat(frame.style.height) * (bottom - top)).toBeCloseTo(0.94 * height);
  expect(useSoundingStore.getState().zoom).toBe("plot");
  fireEvent.click(button("Fit sounding to view"));
  expect([frame.style.width, frame.style.height]).toEqual(["400px", "240px"]);
  expect([viewport.scrollLeft, viewport.scrollTop]).toEqual([0, 0]);
});
