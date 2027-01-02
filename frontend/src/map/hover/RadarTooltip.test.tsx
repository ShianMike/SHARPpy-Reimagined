// @vitest-environment jsdom
import { Blob as NodeBlob } from "node:buffer";
import { crc32, deflateSync } from "node:zlib";
import radar from "@contracts/public/map/radar.shrf?url&inline";
import velocityPalette from "@contracts/public/map/radar-velocity.palette.json";
import { act, cleanup, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createTransport } from "../../lib/backend/fixtureTransport";
import { encodeShrf, parseShrf } from "../../lib/contracts/frames";
import { renderWithBackend } from "../../test/backendHarness";
import { useAppStore } from "../../stores/appStore";
import { useMapStore } from "../../stores/mapStore";
import { useLiveTrackingStore } from "../../stores/liveTrackingStore";
import { useUiStore } from "../../stores/uiStore";
import { RadarScale } from "../../features/tracking/RadarScale";
import { decodeRadarValues, radarCodeAt } from "../radarValues";
import { useHoverStore } from "./hoverStore";
import { RadarTooltip } from "./RadarTooltip";

const codes = [[0, 1, 2, 136], [2, 6, 4, 8], [130, 2, 6, 240], [255, 128, 7, 33], [44, 5, 1, 0]];
const bounds = { west: -100, east: -96, south: 30, north: 35 };
const initial = useMapStore.getState(), app = useAppStore.getState();
const ui = useUiStore.getState();
const clock = useLiveTrackingStore.getState(), now = Date.parse("2026-10-17T08:00:00Z");
const hover = { panel: 0, longitude: -96.5, latitude: 34.5, x: 100, y: 150 };

function chunk(type: string, data: Uint8Array): Buffer {
  const payload = Buffer.concat([Buffer.from(type), data]);
  const size = Buffer.alloc(4), check = Buffer.alloc(4);
  size.writeUInt32BE(data.length); check.writeUInt32BE(crc32(payload));
  return Buffer.concat([size, payload, check]);
}

function scan(metadata: unknown = { values: Array.from({ length: 256 }, (_, code) => code < 2 ? null : code / 2 - 33), folded: 1, lowerBounds: [240] }, extra = 0): Uint8Array<ArrayBuffer> {
  const header = Buffer.alloc(13);
  header.writeUInt32BE(4); header.writeUInt32BE(5, 4); header[8] = 8; header[9] = 3;
  const rows: number[] = [];
  codes.forEach((row, filter) => {
    rows.push(filter);
    row.forEach((value, col) => {
      const left = row[col - 1] ?? 0, up = codes[filter - 1]?.[col] ?? 0, corner = codes[filter - 1]?.[col - 1] ?? 0;
      const p = left + up - corner, a = Math.abs(p - left), b = Math.abs(p - up), c = Math.abs(p - corner);
      const predictor = filter === 0 ? 0 : filter === 1 ? left : filter === 2 ? up : filter === 3 ? Math.floor((left + up) / 2) : a <= b && a <= c ? left : b <= c ? up : corner;
      rows.push((value - predictor + 256) % 256);
    });
  });
  const pixels = deflateSync(Uint8Array.from([...rows, ...new Array<number>(extra).fill(0)]));
  return Uint8Array.from(Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", header),
    ...(metadata === null ? [] : [chunk("tEXt", Buffer.from(`sharppy-radar\0${JSON.stringify(metadata)}`))]),
    chunk("PLTE", Buffer.alloc(768)), chunk("IDAT", pixels), chunk("IEND", new Uint8Array())]));
}

beforeEach(() => {
  vi.spyOn(Date, "now").mockReturnValue(now);
  vi.stubGlobal("Blob", NodeBlob);
  vi.stubGlobal("createImageBitmap", vi.fn().mockResolvedValue({ width: 4, height: 5 }));
  useMapStore.setState(initial, true); useAppStore.setState(app, true); useHoverStore.getState().clear();
  useUiStore.setState(ui, true);
  useLiveTrackingStore.setState({ ...clock, now, selectedTime: null }, true);
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
});
afterEach(() => { cleanup(); useMapStore.setState(initial, true); useAppStore.setState(app, true); useLiveTrackingStore.setState(clock, true); useUiStore.setState(ui, true); useHoverStore.getState().clear(); vi.unstubAllGlobals(); });

it("decodes every PNG filter without losing native codes or values beyond the colour scale", async () => {
  const samples = await decodeRadarValues(new Blob([scan()]));
  if (samples === null) throw new Error("missing samples");
  codes.forEach((row, r) => { row.forEach((code, c) => {
    expect(radarCodeAt(samples, bounds, -99.5 + c, 34.5 - r)).toBe(code);
  }); });
  expect(samples.values[255]).toBe(94.5);
  expect(samples.values[0]).toBeNull(); expect(samples.folded).toBe(1); expect(samples.lowerBounds.has(240)).toBe(true);
  expect(radarCodeAt(samples, bounds, -96, 30)).toBe(0);
  expect(radarCodeAt(samples, bounds, -101, 32)).toBe(0);
  expect(radarCodeAt(samples, bounds, NaN, 32)).toBe(0);
});

function wideScan(codes: readonly number[], rows = [0, 0, 200, 0, 2, 1], side = 2): Uint8Array<ArrayBuffer> {
  const header = Buffer.alloc(13);
  header.writeUInt32BE(side); header.writeUInt32BE(side, 4); header[8] = 8; header[9] = 3;
  const grid = Buffer.alloc(codes.length * 2);
  for (const [index, code] of codes.entries()) grid.writeUInt16LE(code, index * 2);
  const values = [null, null, ...Array.from({ length: 300 }, (_, index) => -30 + index * 0.25)];
  const metadata = deflateSync(Buffer.from(JSON.stringify({
    values, folded: 1, lowerBounds: [300], codes: grid.toString("base64"),
  })));
  const pixels = deflateSync(Uint8Array.from(rows));
  return Uint8Array.from(Buffer.concat([
    Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
    chunk("IHDR", header),
    chunk("zTXt", Buffer.concat([Buffer.from("sharppy-radar\0\0"), metadata])),
    chunk("PLTE", Buffer.alloc(768)),
    chunk("IDAT", pixels),
    chunk("IEND", new Uint8Array()),
  ]));
}

it("decodes compressed 16-bit radar gate codes for high-precision sweeps", async () => {
  const samples = await decodeRadarValues(new Blob([wideScan([0, 300, 2, 1])]));
  expect(samples?.rows.buffer.byteLength).toBe(0);
  expect(samples?.cells).toEqual(Uint16Array.of(0, 300, 2, 1));
  expect(samples?.values[radarCodeAt(samples, bounds, -97, 34)]).toBe(44.5);
  expect(samples?.lowerBounds.has(300)).toBe(true);
});

it("validates the display pixels even when native codes supply the samples", async () => {
  const decode = (rows: number[]) => decodeRadarValues(new Blob([wideScan([0, 300, 2, 1], rows)]));
  await expect(decode([0, 0, 0, 5, 0, 0])).rejects.toThrow("Unsupported radar PNG filter");
  await expect(decode([0, 0, 0, 0, 0])).rejects.toThrow("Truncated radar pixels");
  await expect(decode([0, 0, 0, 0, 0, 0, 0])).rejects.toThrow("exceed their dimensions");
});

it("rejects truncated and out-of-range 16-bit radar gate codes", async () => {
  await expect(decodeRadarValues(new Blob([wideScan([0, 300, 2])]))).rejects.toThrow("dimensions");
  await expect(decodeRadarValues(new Blob([wideScan([0, 302, 2, 1])]))).rejects.toThrow("out of range");
});

it("checks wide scan filters across decompression chunks without mistaking pixels for filters", async () => {
  const side = 300;
  const rows = new Array<number>((side + 1) * side).fill(255);
  for (let i = 0; i < rows.length; i += side + 1) rows[i] = 2;
  const codes = new Array<number>(side * side).fill(300);
  const read = () => decodeRadarValues(new Blob([wideScan(codes, rows, side)]));
  const samples = await read();
  expect(samples?.cells?.at(-1)).toBe(300);
  expect(samples?.rows.byteLength).toBe(0);
  rows[(side - 1) * (side + 1)] = 5;
  await expect(read()).rejects.toThrow("Unsupported radar PNG filter");
});

it("ignores images without native values and rejects malformed calibration or oversized decompression", async () => {
  await expect(decodeRadarValues(new Blob([scan(null)]))).resolves.toBeNull();
  await expect(decodeRadarValues(new Blob([scan({ values: [1], folded: null, lowerBounds: [] })]))).rejects.toThrow("256");
  await expect(decodeRadarValues(new Blob([scan(undefined, 1)]))).rejects.toThrow("dimensions");
  const truncated = scan().slice(0, -15);
  await expect(decodeRadarValues(new Blob([truncated]))).rejects.toThrow();
});

it.each([
  ["reflectivity", "Base Reflectivity", "dBZ", 35, "35.0 dBZ", 12],
  ["velocity", "Velocity", "mph", -100, "-86.9 kt", 10],
  ["correlation-coefficient", "Correlation Coefficient", "", 0.987, "0.987", 12],
  ["echo-tops", "Enhanced Echo Tops", "kft", 40, "40.0 kft", 0],
])("shows %s from the hovered panel and scan without requesting on pointer moves", async (product, label, units, value, text, delay) => {
  useAppStore.getState().setActiveWorkspace("live");
  useMapStore.getState().setRadarScope("site"); useMapStore.getState().setLayerVisible("radar", true);
  useMapStore.getState().setRadarSite("KTLX"); useMapStore.getState().setRadarProduct(product);
  const values = Array.from({ length: 256 }, (_, code) => code < 2 ? null : code === 136 ? value : code === 240 ? 50 : code / 2 - 33);
  const png = scan({ values, folded: product === "echo-tops" || product === "correlation-coefficient" ? null : 1, lowerBounds: product === "echo-tops" ? [240] : [] });
  const source = parseShrf(Uint8Array.from(atob(radar.split(",")[1] ?? ""), (char) => char.charCodeAt(0)).buffer);
  const transport = createTransport(), call = transport.call.bind(transport);
  const request = vi.fn<typeof transport.call>((command, args) => command === "get_radar_site_frame"
    ? Promise.resolve(encodeShrf({ ...source.header, ...(product === "velocity" ? { palette: velocityPalette } : {}), kind: "radar-site", siteId: "KTLX", product, label, units, elevationAngle: product === "echo-tops" ? null : 0.5, bounds, validTime: new Date(now - delay * 60_000).toISOString().replace(".000Z", "Z") }, png)) : call(command, args));
  transport.call = request;
  const { queryClient, view } = renderWithBackend(<><RadarTooltip panel={0} /><RadarScale panel={0} /></>, transport);
  act(() => { useHoverStore.getState().setPointer(hover); });
  await waitFor(() => { expect(screen.getByTestId("pointer-value").textContent).toContain(text); });
  const readout = screen.getByTestId("pointer-value");
  expect(readout.getAttribute("aria-description")).toBe(label);
  expect(readout.querySelector("span")?.textContent).toBe(product === "echo-tops" ? "KTLX" : "KTLX · 0.5°");
  expect(readout.textContent).not.toContain(label);
  expect(screen.getByTestId("radar-scale").getAttribute("aria-description")).toContain("Scan 2026-10-17");
  if (product === "velocity") {
    const count = request.mock.calls.length;
    expect(screen.getByTestId("radar-scale").getAttribute("aria-description")).toContain("Velocity · kt");
    act(() => { useUiStore.getState().setUnits({ temperature: "°F", wind: "mph" }); });
    expect(screen.getByTestId("pointer-value").textContent).toContain("-100 mph");
    expect(screen.getByTestId("radar-scale").getAttribute("aria-description")).toContain("Velocity · mph");
    act(() => { useUiStore.getState().setUnits({ temperature: "°C", wind: "m/s" }); });
    expect(screen.getByTestId("pointer-value").textContent).toContain("-44.7 m/s");
    expect(request).toHaveBeenCalledTimes(count);
    act(() => { useUiStore.getState().setUnits(ui.units); });
  }
  await waitFor(() => { expect(screen.queryByRole("img", { name: "Radar scan is 12 minutes behind the selected time" }) !== null).toBe(delay > 10); });
  act(() => { useHoverStore.getState().setOutlook({ label: "Tornado Warning", description: "", title: "NWS", subtitle: "", x: 100, y: 150 }); });
  expect(screen.getByTestId("pointer-value").textContent).toContain(text);
  act(() => { useHoverStore.getState().setOutlook(null); });
  const calls = request.mock.calls.length;
  act(() => { useHoverStore.getState().setPointer({ ...hover, longitude: -98.5, x: 120 }); });
  expect(screen.getByTestId("pointer-value").textContent).toContain(product === "echo-tops" || product === "correlation-coefficient" ? "No data" : "Range folded");
  act(() => { useHoverStore.getState().setPointer({ ...hover, longitude: -99.5 }); });
  expect(screen.getByTestId("pointer-value").textContent).toContain("No data");
  if (product === "echo-tops") {
    act(() => { useHoverStore.getState().setPointer({ ...hover, latitude: 32.5 }); });
    expect(screen.getByTestId("pointer-value").textContent).toContain("≥ 50.0 kft");
  }
  expect(request).toHaveBeenCalledTimes(calls);
  act(() => { useHoverStore.getState().setPointer({ ...hover, panel: 1 }); });
  expect(screen.queryByTestId("pointer-value")).toBeNull();
  act(() => { useHoverStore.getState().setPointer(hover); useMapStore.getState().setLayerVisible("radar", false); });
  expect(screen.queryByTestId("pointer-value")).toBeNull();
  view.unmount(); queryClient.clear();
});
