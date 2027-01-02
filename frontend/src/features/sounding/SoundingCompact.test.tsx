// @vitest-environment jsdom
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import summaryExample from "@contracts/public/soundings/summary.example.json";
import viewExample from "@contracts/public/soundings/view.example.json";
import { createTransport } from "../../lib/backend/fixtureTransport";
import { parseSoundingSummary } from "../../lib/contracts/soundings";
import { useAppStore } from "../../stores/appStore";
import { useSoundingStore } from "../../stores/soundingStore";
import { renderWithBackend } from "../../test/backendHarness";
import { SoundingWorkspace } from "./SoundingWorkspace";

const summary = parseSoundingSummary(summaryExample);
const image = { ...viewExample, width: 3260, height: 2198,
  image: btoa(String.fromCharCode(0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13)) };
let width = 0, height = 0;
const measurements = new Set<() => void>();

beforeEach(() => {
  width = 304;
  height = 530;
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockImplementation(() => width);
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockImplementation(() => height);
  vi.stubGlobal("ResizeObserver", class {
    constructor(private readonly resize: () => void) {}
    observe() { measurements.add(this.resize); }
    disconnect() { measurements.delete(this.resize); }
  });
  Object.defineProperty(URL, "createObjectURL", { configurable: true, value: () => "blob:fixture" });
  Object.defineProperty(URL, "revokeObjectURL", { configurable: true, value: () => undefined });
});
afterEach(() => {
  cleanup();
  measurements.clear();
  useSoundingStore.setState(useSoundingStore.getInitialState(), true);
  useAppStore.setState(useAppStore.getInitialState(), true);
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

function mount(active = true, base = createTransport()) {
  if (active) useSoundingStore.getState().add(summary);
  const render = vi.fn(() => Promise.resolve(image));
  renderWithBackend(<SoundingWorkspace />, { ...base,
    call: (command, args) => command === "render_sounding_view" ? render() : base.call(command, args) });
  return { user: userEvent.setup(), render };
}
const tab = (name: string) => screen.getByRole("tab", { name });
const panel = (name: string) => screen.getByRole("tabpanel", { name });
const resize = (w: number, h: number): void => {
  width = w; height = h;
  act(() => { measurements.forEach((measure) => { measure(); }); });
};

it("navigates all three views with the keyboard, then opens the submitted sounding in Chart", async () => {
  const { user, render } = mount(false);
  const views = within(screen.getByRole("tablist", { name: "Sounding view" }));
  expect(views.getAllByRole("tab").map((button) => button.textContent)).toEqual(["Sources", "Chart", "Controls"]);
  await user.tab();
  expect(document.activeElement).toBe(tab("Sources"));
  await user.keyboard("{ArrowLeft}");
  expect(document.activeElement).toBe(tab("Controls"));
  expect(panel("Controls").id).toBe(tab("Controls").getAttribute("aria-controls"));
  await user.keyboard("{ArrowRight}{ArrowRight}");
  expect(document.activeElement).toBe(tab("Chart"));
  expect(panel("Chart").id).toBe(tab("Chart").getAttribute("aria-controls"));
  await user.click(screen.getByRole("button", { name: "Choose a Source" }));
  await waitFor(() => { expect(document.activeElement).toBe(tab("Obs.")); });
  await user.type(screen.getByRole("textbox", { name: "Station" }), "72357");
  await user.click(screen.getByRole("button", { name: "Open sounding" }));
  await screen.findByTestId("sounding-image");
  expect(document.activeElement).toBe(tab("Chart"));
  expect(panel("Chart").textContent).toContain("72357");
  expect(screen.queryByRole("tablist", { name: "Source" })).toBeNull();
  await user.keyboard("{End}");
  expect(screen.getByRole("toolbar", { name: "Sounding image controls" })).toBeTruthy();
  expect(screen.queryByRole("tabpanel", { name: "Chart" })).toBeNull();
  await user.keyboard("{Home}");
  expect(screen.getByRole<HTMLInputElement>("textbox", { name: "Station" }).value).toBe("72357");
  expect(render).toHaveBeenCalledOnce();
});

it("keeps files, edit drafts, zoom and the image mounted across tabs, rotation and split view", async () => {
  useSoundingStore.getState().setSource("file");
  const { user, render } = mount();
  const chart = await screen.findByTestId("sounding-image");
  const frame = chart.parentElement;
  expect(frame?.style.getPropertyValue("--image-width")).toBe("304px");
  await user.click(screen.getByRole("button", { name: "Zoom in" }));
  expect(frame?.style.getPropertyValue("--image-width")).toBe("380px");
  await user.click(tab("Sources"));
  expect(screen.getByTestId("sounding-viewer").hasAttribute("inert")).toBe(true);
  await user.upload(screen.getByLabelText("File", { selector: "input" }), new File(["sample"], "profile.buf"));
  await user.click(tab("Controls"));
  await user.click(screen.getByRole("button", { name: "Edit profile" }));
  const input = screen.getByRole<HTMLInputElement>("spinbutton", { name: "Temperature °C" });
  await user.clear(input); await user.type(input, "24");
  await user.click(tab("Chart"));
  expect(screen.getByText("Drag a point to edit its level.")).toBeTruthy();
  resize(780, 312);
  expect(tab("Chart").getAttribute("aria-selected")).toBe("true");
  resize(1010, 690);
  expect(screen.queryByRole("tab", { name: "Chart" })).toBeNull();
  expect(screen.getByRole("button", { name: "Hide controls" })).toBeTruthy();
  expect(input.value).toBe("24");
  resize(368, 680);
  await user.click(tab("Sources"));
  expect(screen.getByText("profile.buf")).toBeTruthy();
  await user.click(screen.getByRole("button", { name: summary.title }));
  expect(tab("Chart").getAttribute("aria-selected")).toBe("true");
  expect(screen.getByTestId("sounding-image")).toBe(chart);
  expect(frame?.style.getPropertyValue("--image-width")).toBe("380px");
  await user.click(tab("Controls"));
  expect(screen.getByRole("spinbutton", { name: "Temperature °C" })).toBe(input);
  expect(input.value).toBe("24");
  expect(render).toHaveBeenCalledOnce();
});

it("keeps the focused form visible when the split view becomes compact and restores tab focus on rotation", async () => {
  width = 1024;
  height = 720;
  const { user } = mount();
  await screen.findByTestId("sounding-image");
  const station = screen.getByRole<HTMLInputElement>("textbox", { name: "Station" });
  await user.type(station, "72357");
  resize(464, 760);
  expect(tab("Sources").getAttribute("aria-selected")).toBe("true");
  expect(document.activeElement).toBe(station);
  expect(station.value).toBe("72357");
  await user.click(tab("Controls"));
  resize(980, 680);
  await waitFor(() => { expect(document.activeElement).toBe(tab("Controls")); });
  resize(350, 650);
  await waitFor(() => { expect(document.activeElement).toBe(tab("Controls")); });
  expect(panel("Controls").hasAttribute("hidden")).toBe(false);
});

it("leaves a failed request and the entered station in Sources", async () => {
  const { user, render } = mount(false, createTransport("sounding-error"));
  const station = screen.getByRole<HTMLInputElement>("textbox", { name: "Station" });
  await user.type(station, "72357");
  await user.click(screen.getByRole("button", { name: "Open sounding" }));
  await screen.findByTestId("observed-error");
  expect(tab("Sources").getAttribute("aria-selected")).toBe("true");
  expect(station.value).toBe("72357");
  expect(render).not.toHaveBeenCalled();
});

it("keeps the keyboard closed on a picker tap, supports keyboard search and a signed decimal keypad", async () => {
  const { user } = mount(false);
  await user.click(tab("Model"));
  const trigger = await screen.findByRole("combobox", { name: "Model" });
  await user.click(trigger);
  expect(document.activeElement).toBe(screen.getByRole("button", { name: "Close model picker" }));
  await user.keyboard("{Escape}");
  await waitFor(() => { expect(document.activeElement).toBe(trigger); });
  await user.keyboard("{ArrowDown}");
  expect(document.activeElement).toBe(screen.getByRole("searchbox", { name: "Search models" }));
  await user.keyboard("HRRR{ArrowDown}{Enter}");
  expect(document.activeElement).toBe(trigger);
  expect(trigger.textContent).toContain("HRRR");
  const input = screen.getByRole<HTMLInputElement>("textbox", { name: "Longitude" });
  await user.clear(input);
  await user.type(input, "97.4");
  const changeSign = screen.getByRole("button", { name: "Change sign of longitude" });
  await user.click(changeSign);
  expect(input.value).toBe("-97.4");
  expect(input.getAttribute("aria-invalid")).toBe("false");
  await user.click(changeSign);
  expect(input.value).toBe("97.4");
});

it("keeps Sources visible after closing a profile, even when another becomes active", async () => {
  useSoundingStore.getState().add({ ...summary, soundingId: "other", title: "Other profile" });
  const { user } = mount();
  await screen.findByTestId("sounding-image");
  await user.click(tab("Sources"));
  await user.click(screen.getByRole("button", { name: `Close ${summary.title}` }));
  expect(tab("Sources").getAttribute("aria-selected")).toBe("true");
  await user.click(screen.getByRole("button", { name: "Other profile" }));
  expect(panel("Chart").textContent).toContain("Other profile");
});

async function touchChart() {
  const result = mount();
  const frame = (await screen.findByTestId("sounding-image")).parentElement;
  if (!frame) throw new Error("Missing image frame");
  vi.spyOn(frame, "getBoundingClientRect").mockReturnValue(new DOMRect(0, 0, 304, 205));
  frame.setPointerCapture = vi.fn();
  frame.hasPointerCapture = () => false;
  const touch = (x: number, y: number, id = 1) => ({ pointerType: "touch", pointerId: id, clientX: x, clientY: y, button: 0 });
  return { ...result, frame, touch };
}

it("retains tapped levels after touch leaves and supports fine steps without overlapping popups", async () => {
  const { user, frame, touch, render } = await touchChart();
  const target = viewExample.inspection.levels.find((level) => level.pressure === 850);
  if (!target?.hodograph) throw new Error("Missing plotted level");
  const tap = touch(65, target.y * 205);
  fireEvent.pointerDown(frame, tap); fireEvent.pointerUp(frame, tap); fireEvent.pointerLeave(frame, tap);
  const status = screen.getByRole("status", { name: "Selected level" });
  expect(status.textContent).toContain("850.0 hPa");
  expect(panel("Chart").textContent).toContain("191° / 28.3 kt");
  expect(screen.queryByRole("status", { name: "Skew-T readout" })).toBeNull();
  await user.click(screen.getByRole("button", { name: "Higher level" }));
  expect(status.textContent).not.toContain("850.0 hPa");
  await user.click(screen.getByRole("button", { name: "Lower level" }));
  expect(status.textContent).toContain("850.0 hPa");
  const wind = touch(target.hodograph.x * 304, target.hodograph.y * 205);
  fireEvent.pointerDown(frame, wind); fireEvent.pointerUp(frame, wind);
  expect(status.textContent).toContain("850.0 hPa");
  expect(render).toHaveBeenCalledOnce();
});

it("fits the Skew-T bounds directly, with a way back to the whole sounding", async () => {
  const { user, frame, render } = await touchChart();
  await user.click(screen.getByRole("button", { name: "Fit Skew-T" }));
  const fittedWidth = parseFloat(frame.style.getPropertyValue("--image-width"));
  expect(fittedWidth).toBeGreaterThan(width);
  expect(fittedWidth * (image.inspection.bounds.right - image.inspection.bounds.left)).toBeLessThanOrEqual(width);
  await user.click(screen.getByRole("button", { name: "Fit sounding to view" }));
  expect(frame.style.getPropertyValue("--image-width")).toBe("304px");
  expect(render).toHaveBeenCalledOnce();
});

it("uses two fingers on an editable point for zoom without submitting a drag", async () => {
  const { user, frame, touch, render } = await touchChart();
  await user.click(tab("Controls"));
  await user.click(screen.getByRole("button", { name: "Edit profile" }));
  await user.click(tab("Chart"));
  const point = image.points[0];
  if (!point) throw new Error("Missing editable point");
  const x = point.x * 304, y = point.y * 205;
  fireEvent.pointerDown(frame, touch(x, y));
  fireEvent.pointerDown(frame, touch(x + 30, y, 2));
  fireEvent.pointerMove(frame, touch(x - 30, y));
  fireEvent.pointerUp(frame, touch(x - 30, y));
  fireEvent.pointerUp(frame, touch(x + 30, y, 2));
  expect(frame.style.getPropertyValue("--image-width")).toBe("608px");
  await user.click(screen.getByRole("button", { name: "Done" }));
  expect(document.activeElement).toBe(screen.getByRole("region", { name: /^Sounding image/u }));
  expect(screen.getByRole("status", { name: "Selected level" })).toBeTruthy();
  expect(render).toHaveBeenCalledOnce();
});

it("separates a pinch, a pan and a cancelled touch from level selection or edits", async () => {
  const { user, frame, touch, render } = await touchChart();
  fireEvent.pointerDown(frame, touch(100, 90));
  fireEvent.pointerDown(frame, touch(150, 90, 2));
  fireEvent.pointerMove(frame, touch(200, 90, 2));
  fireEvent.pointerUp(frame, touch(200, 90, 2));
  fireEvent.pointerUp(frame, touch(100, 90));
  expect(frame.style.getPropertyValue("--image-width")).toBe("608px");
  const viewport = screen.getByRole("region", { name: /^Sounding image/u });
  const { scrollLeft, scrollTop } = viewport;
  fireEvent.pointerDown(frame, touch(120, 90));
  fireEvent.pointerMove(frame, touch(70, 75));
  fireEvent.pointerUp(frame, touch(70, 75));
  expect(viewport.scrollLeft).toBe(scrollLeft + 50);
  expect(viewport.scrollTop).toBe(scrollTop + 15);
  fireEvent.pointerDown(frame, touch(70, 90));
  fireEvent.pointerCancel(frame, touch(70, 90));
  fireEvent.pointerUp(frame, touch(70, 90));
  expect(screen.queryByTestId("level-highlights")).toBeNull();
  await user.click(screen.getByRole("button", { name: "Fit sounding to width" }));
  expect(frame.style.getPropertyValue("--image-width")).toBe("304px");
  expect(viewport.scrollLeft).toBe(0);
  expect(viewport.scrollTop).toBe(0);
  expect(render).toHaveBeenCalledOnce();
});
