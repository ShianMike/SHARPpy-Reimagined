// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import fixture from "@contracts/public/map/reports.json";
import surface from "@contracts/public/map/surface.json";
import { afterEach, describe, expect, it } from "vitest";
import { ReportPopup } from "./ReportPopup";
import { useHoverStore } from "./hoverStore";
import { parseStormReports } from "../../lib/contracts/reports";
import { parseSurfacePlots } from "../../lib/contracts/surface";
import type { ReportPoint } from "../../types/map";
import type { SurfacePlot } from "../../types/surface";
import { DEFAULT_UNITS } from "../../lib/displayUnits";
import { useAppStore } from "../../stores/appStore";
import { useUiStore } from "../../stores/uiStore";
import { handleGlobalKey } from "../../app/shortcuts";

afterEach(() => { cleanup(); useHoverStore.getState().clear(); useUiStore.getState().setUnits(DEFAULT_UNITS); useAppStore.setState(useAppStore.getInitialState(), true); });
const plots = parseSurfacePlots(surface).plots;
const [storm] = parseStormReports(fixture).reports;
function show(overrides: Partial<ReportPoint> | SurfacePlot = {}) {
  if (storm === undefined) throw new Error("Missing report fixture");
  useHoverStore.getState().pin("availability" in overrides
    ? { kind: "surface", panel: 0, plot: overrides }
    : { kind: "storm", panel: 0, report: { ...storm, ...overrides } });
  render(<ReportPopup />);
  return screen.getByRole("dialog");
}

describe("report popup details", () => {
  it("converts a wind magnitude in the title or facts, while leaving hail sizes unchanged", () => {
    useUiStore.getState().setUnits({ temperature: "°C", wind: "m/s" });
    const dialog = show({ label: "Wind", description: "Event time: 14 Oct 2038Z\nMagnitude: 65 kt" });
    expect(dialog.textContent).toContain("33.4 m/s");
    if (storm === undefined) throw new Error("Missing report fixture");
    act(() => { useHoverStore.getState().pin({ kind: "storm", panel: 0,
      report: { ...storm, label: "Hail 2 in", description: "Event time: 14 Oct 2038Z\nMagnitude: 2 in", caption: "" } }); });
    expect(dialog.querySelector("header")?.textContent).toBe("Hail 2 in");
  });

  it("reads observation temperatures from numbers even when the prose changes", () => {
    useUiStore.getState().setUnits({ temperature: "°F", wind: "kt" });
    const plot = plots[0];
    if (plot === undefined) throw new Error("Missing observation");
    const dialog = show({ ...plot, description: "Provider wording changed.", temperatureC: 21.38, dewpointC: null });
    expect(dialog.textContent).toContain("70.5 °F");
    expect(dialog.textContent).toContain("missing");
    expect(dialog.textContent).toContain("Provider wording changed.");
  });
  it("updates observation readings and gusts without changing timing, missing status or provider text", () => {
    const plot = plots[0];
    if (plot === undefined) throw new Error("Missing observation");
    const dialog = show(plot);
    act(() => { useUiStore.getState().setUnits({ temperature: "°F", wind: "km/h" }); });
    expect(dialog.textContent).toContain("70.7 °F");
    expect(dialog.textContent).toContain("54 °F");
    expect(dialog.textContent).toContain("270° at 37 km/h, gusting 51.9 km/h");
    expect(dialog.textContent).toContain("2026-10-04 21:00:00Z");
    expect(dialog.textContent).toContain("Source: NOAA/NWS API station observation");
  });
  it("separates location, labeled facts, narrative and attribution without repeating the magnitude", () => {
    const dialog = show();
    const header = dialog.querySelector("header"), footer = dialog.querySelector("footer");
    if (header === null || footer === null) throw new Error("Missing report sections");
    expect(within(header).getByText("Wind 59.1 kt")).toBeTruthy();
    expect(within(header).getByText("Norman, Cleveland, OK")).toBeTruthy();
    expect(dialog.querySelector("dl")?.textContent).toBe("Event time04 Oct 2005ZSourceMESONET (report source)");
    expect(screen.queryByText("Magnitude")).toBeNull();
    expect(screen.queryByText("68 mph")).toBeNull();
    expect(screen.getByText("Measured wind gust").tagName).toBe("P");
    expect(within(footer).getByText("Issuing office: NWS WFO OUN")).toBeTruthy();
    expect(within(footer).getByText("Provider: NWS Local Storm Reports via Iowa Environmental Mesonet")).toBeTruthy();
  });

  it("retains a magnitude absent from the title, unknown lines, multiple paragraphs and escaped provider text", () => {
    const dialog = show({ label: "Wind", description: "Event time: 14 Oct 2038Z\r\nMagnitude: 64 mph\r\n\r\nMeasured gust.\r\nDamage: a fence fell.\r\n<img src=x onerror=alert(1)>" });
    expect(dialog.querySelector("header")?.textContent).toBe("Wind");
    expect(screen.getByText("55.6 kt").tagName).toBe("DD");
    for (const line of ["Measured gust.", "Damage: a fence fell.", "<img src=x onerror=alert(1)>"]) {
      expect(screen.getByText(line).tagName).toBe("P");
    }
    expect(dialog.querySelector("img")).toBeNull();
  });

  it("separates the station, observation time, individual readings and source", () => {
    const plot = plots[0];
    if (plot === undefined) throw new Error("Missing surface fixture");
    const rawMetar = "METAR KOUN 042100Z 27020G28KT 10SM FEW050 22/12 A2992 RMK TEST";
    const dialog = show({ ...plot, rawMetar });
    fireEvent.pointerDown(document.body);
    expect(within(dialog).getByText(rawMetar)).toBeTruthy();
    expect(screen.getByRole("dialog")).toBe(dialog);
    const header = dialog.querySelector("header"), footer = dialog.querySelector("footer");
    if (header === null || footer === null) throw new Error("Missing observation sections");
    expect([...header.querySelectorAll("h2, p")].map((p) => p.textContent)).toEqual(["KOUN", "Norman"]);
    const sections = [...dialog.querySelectorAll("dl")];
    expect(sections).toHaveLength(2);
    const [timing, readings] = sections;
    if (timing === undefined || readings === undefined) throw new Error("Missing observation detail groups");
    expect([...timing.querySelectorAll("dd")].map((dd) => dd.textContent)).toEqual(["2026-10-04 21:00:00Z", "+0 min from requested"]);
    expect([...readings.querySelectorAll("dd")].map((dd) => dd.textContent)).toEqual(["21.5 °C", "12.2 °C", "270° at 20 kt, gusting 28 kt"]);
    expect(dialog.querySelectorAll("dt")).toHaveLength(5);
    expect(within(footer).getByText("Source: NOAA/NWS API station observation")).toBeTruthy();
  });

  it.each([
    [1, "calm (0 kt)"], [2, "12 kt; direction missing"], [3, "180° at 8 kt"],
  ] as const)("keeps the complete wind reading and status for surface fixture %s", (index, value) => {
    const plot = plots[index];
    if (plot === undefined) throw new Error("Missing surface fixture");
    const dialog = show(plot);
    expect(screen.getByText(value).tagName).toBe("DD");
    if (plot.stale) expect(screen.getByText("Stale/mismatched: more than 30 minutes from requested time").tagName).toBe("P");
    expect(dialog.querySelectorAll("dt")).toHaveLength(5);
  });

  it.each([4, 5])("preserves unavailable and failed observation messages for fixture %s", (index) => {
    const plot = plots[index];
    if (plot === undefined) throw new Error("Missing surface fixture");
    const dialog = show(plot);
    expect(dialog.querySelector("dl")).toBeNull();
    expect(screen.getByText(plot.description.split("\n")[0] ?? "").tagName).toBe("P");
    expect(dialog.querySelector("footer")?.textContent).toBe("Source: NOAA/NWS API station catalogue");
  });

  it("preserves missing readings, extra paragraphs and times without an offset", () => {
    const plot = plots[2];
    if (plot === undefined) throw new Error("Missing surface fixture");
    const description = plot.description.replace(/ \(\+0 min from requested\)/, "").replace("33.0 °C", "missing") + "\nAdditional note: test.";
    const dialog = show({ ...plot, temperatureC: null, description });
    expect(screen.getByText("missing").tagName).toBe("DD");
    expect(screen.getByText("Additional note: test.").tagName).toBe("P");
    expect(screen.queryByText("Time offset")).toBeNull();
    expect(dialog.querySelectorAll("dt")).toHaveLength(4);
  });

  it("keeps a sparse report open on pointer exit until a forecast point is selected", () => {
    const dialog = show({ description: "", caption: "TOR", label: "Tornado" });
    expect(dialog.querySelector("h2")?.textContent).toBe("Tornado");
    act(() => { useHoverStore.getState().clear(true); });
    fireEvent.click(within(dialog).getByRole("button", { name: "Select forecast point" }));
    expect(useAppStore.getState().selectedPoint).toEqual({ longitude: storm?.longitude, latitude: storm?.latitude });
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("closes a pinned spotter card on Escape without clearing the selected station", () => {
    useAppStore.getState().setActiveWorkspace("live");
    useAppStore.getState().selectStation("72357");
    useHoverStore.setState({
      pinned: {
        kind: "spotter",
        panel: 0,
        position: { latitude: 35.2, longitude: -97.4, updatedAt: "2026-10-04T21:00:00Z", chaseCam: false, displayName: "Spotter 1" },
      },
    });
    document.addEventListener("keydown", handleGlobalKey);
    try {
      render(<ReportPopup />);
      const dialog = screen.getByRole("dialog");
      fireEvent.keyDown(dialog, { key: "Escape" });
      expect(useHoverStore.getState().pinned).toBeNull();
      expect(useAppStore.getState().selectedStationId).toBe("72357");
    } finally {
      document.removeEventListener("keydown", handleGlobalKey);
    }
  });
});
