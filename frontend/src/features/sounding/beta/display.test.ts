import { describe, expect, it, vi } from "vitest";
import { DEFAULT_UNITS } from "../../../lib/displayUnits";
import { levelReadings } from "../levelReadings";
import { axisY, skewGeometry, temperatureScale, type Drawing } from "./drawing";
import { inspectionFor } from "./inspection";
import { drawLayers } from "./layers";
import { data, layerInk } from "./plotFixture";
import { lowerTable, parcelTable, windTable } from "./tables";
import { drawThermal } from "./thermal";
import { windGeometry } from "./winds";
import { winterTable } from "./winter";

describe("Beta display units", () => {
  it.each(["source", "°C", "°F"] as const)("keeps a Celsius grid with %s temperature readings", preference => {
    const row = data.parcels[0];
    if (!row) throw new Error("Missing profile row");
    const d = { ...layerInk(), temperature: temperatureScale(preference), clip: vi.fn(), humidityColors: ["gray"] };
    const skew = skewGeometry(false);
    drawThermal(d as unknown as Drawing, { ...data, levels: data.levels.slice(0, 1) }, row, false, skew);
    const ticks = d.mono.mock.calls.filter(([, , cy]) => cy === axisY);
    expect(ticks.map(([v]) => v)).toEqual(["-40°", "-30°", "-20°", "-10°", "0°C", "10°", "20°", "30°", "40°", "50°"]);
    expect(ticks[4]).toEqual(["0°C", skew.x(0, 1050), axisY, 17, d.water, "center"]);
    const readings = d.text.mock.calls.map(([v]) => v).filter(v => /°[CF]$/u.test(v));
    expect(readings).toEqual(preference === "°F" ? ["80.9°F", "74.2°F"] : ["27.2°C", "23.5°C"]);
  });

  it.each([true, false])("applies display units to the same readings during inspection in Winter=%s", winter => {
    const view = inspectionFor(data, windGeometry(data, {}, winter), true, skewGeometry(true), winter);
    const level = view.inspection.levels[0];
    if (!level) throw new Error("Missing surface level");
    const fahrenheit = levelReadings(level, { ...DEFAULT_UNITS, temperature: "°F" }, view.beta.winter);
    expect(fahrenheit.skew).toEqual(expect.arrayContaining([
      ["Temperature", "80.9 °F"], ["Dewpoint", "74.2 °F"], ["Wet Bulb", "24.5 °C"], ["Virtual Temp", "30.5 °C"],
    ]));
  });

  it("limits Fahrenheit to the dry-bulb temperature and dewpoint in Severe", () => {
    const d = { ...layerInk(), temperature: temperatureScale("°F") };
    const draw = d as unknown as Drawing;
    windTable(draw, data, false);
    expect(d.mono.mock.calls.slice(0, 2).map(([v]) => v)).toEqual(["80.9 °F", "74.2 °F"]);
    drawLayers(draw, data, 184, false);
    expect(d.mono.mock.calls.map(([v]) => v)).toEqual(expect.arrayContaining(["-30°", "-10°", "7.1"]));
    expect(d.text.mock.calls.map(([v]) => v)).toContain("°C/km");
    d.mono.mockClear();
    parcelTable(draw, data.parcels, "MU");
    expect(d.mono.mock.calls[9]?.[0]).toBe("-8");
    d.text.mockClear();
    lowerTable(draw, { ...data, metrics: { ...data.metrics, convectiveF: 86, lapse03: 6.3 } }, false);
    expect(d.text.mock.calls.map(([v]) => v)).toContain("°C/km");
    const rate = d.text.mock.calls.find(([name]) => name === "0–3 km");
    if (!rate) throw new Error("Missing 0–3 km rate");
    expect(d.mono.mock.calls.find(([, x, cy]) => x > rate[1] && cy === rate[2])?.[0]).toBe("6.3");
    expect(d.mono.mock.calls.map(([v]) => v)).toContain("30 °C");
    expect(d.mono.mock.calls.some(([v]) => v.includes("°F"))).toBe(false);
    expect(d.temperature.absolute(null)).toBe("—");
    expect(temperatureScale("source").absolute(data.levels[0]?.tmpc)).toBe("27.2 °C");
  });

  it("keeps Winter diagnostics in Celsius alongside Fahrenheit surface readings", () => {
    const winter = data.winter;
    if (!winter) throw new Error("Missing fixture");
    const d = { ...layerInk(), temperature: temperatureScale("°F") };
    const ink = d as unknown as Drawing;
    winterTable(ink, data);
    expect(d.mono.mock.calls.map(([v]) => v)).toEqual(expect.arrayContaining(["4.9 °C", "3.7 °C"]));
    d.mono.mockClear();
    lowerTable(ink, { ...data, winter: { ...winter, windChill: -8.7, inversion: 0 } }, true);
    const values = d.mono.mock.calls.map(([v]) => v);
    expect(values.slice(0, 4)).toEqual(["80.9 °F", "74.2 °F", "24.5 °C", "-8.7 °C"]);
    expect(values).toEqual(expect.arrayContaining(["4.1 °C/km", "0.0 °C"]));
  });
});
