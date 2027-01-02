// @vitest-environment jsdom
import catalog from "@contracts/public/map/catalog.json";
import models from "@contracts/public/soundings/models.catalog.json";
import { act, cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createTransport } from "../../lib/backend/fixtureTransport";
import { parseMapCatalog } from "../../lib/contracts/map";
import { parseModelCatalog } from "../../lib/contracts/soundings";
import { renderWithBackend } from "../../test/backendHarness";
import { resolveForecast } from "../forecast/useForecast";
import { useMapStore } from "../../stores/mapStore";
import { useAppStore } from "../../stores/appStore";
import { useUiStore } from "../../stores/uiStore";
import { DEFAULT_FORECAST_EXPORT_SETTINGS } from "../../stores/forecastExportSettings";
import { ForecastExportDialog } from "./ForecastExportDialog";
import { defaultProductFor } from "../../map/panelField";
import type { exportForecast } from "./exportForecast";

const actions = vi.hoisted(() => ({ exportForecast: vi.fn<typeof exportForecast>(), copyGif: vi.fn() }));
const hourChip = (hour: number) => screen.getByRole<HTMLInputElement>("checkbox", { name: `Export forecast hour ${String(hour)}` });
vi.mock("./exportForecast", async (original) => ({ ...await original<typeof import("./exportForecast")>(), exportForecast: actions.exportForecast }));
vi.mock("./forecastClipboard", async (original) => ({ ...await original<typeof import("./forecastClipboard")>(), copyForecastGif: actions.copyGif }));

beforeEach(() => {
  useMapStore.getState().setLayerVisible("model-field", true);
  useUiStore.setState({ forecastExport: DEFAULT_FORECAST_EXPORT_SETTINGS });
});
afterEach(() => { cleanup(); useAppStore.setState({ platform: "browser" }); useMapStore.setState(useMapStore.getInitialState(), true); useUiStore.setState({ forecastExport: DEFAULT_FORECAST_EXPORT_SETTINGS }); vi.resetAllMocks(); vi.unstubAllGlobals(); });

function forecastFixture() {
  const inventory = parseMapCatalog(catalog), product = inventory.products[0];
  const context = resolveForecast(parseModelCatalog(models).models, inventory, { modelKey: "hrrr", runTime: null, forecastHour: 0 });
  if (context === null || product === undefined) throw new Error("Forecast fixture missing");
  return { product, context };
}

it("shows the hour grid without animation-only controls in image mode", () => {
  const { product, context } = forecastFixture();
  const anchor = document.createElement("button"); document.body.append(anchor);
  const { view, queryClient } = renderWithBackend(<ForecastExportDialog anchor={anchor} context={context} product={product} panel={0} onClose={vi.fn()} />, createTransport());
  expect(screen.getByRole("group", { name: "Export type" })).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Image" }));
  expect(screen.getByRole("button", { name: "Image" }).getAttribute("aria-pressed")).toBe("true");
  expect(screen.getByRole("group", { name: "Hours to export" })).toBeTruthy();
  expect(hourChip(0).checked).toBe(true);
  expect(screen.getByRole("combobox", { name: "Export resolution" }).textContent).toContain("1920 × 1080");
  expect(screen.queryByRole("combobox", { name: "Time per forecast hour" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Create GIF" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Create WebP" })).toBeNull();
  expect(screen.getByRole("button", { name: "Create PNG" }).hasAttribute("disabled")).toBe(false);
  fireEvent.click(screen.getByRole("button", { name: "Clear" }));
  expect(screen.getByRole("status").textContent).toBe("Select at least one forecast hour.");
  expect(screen.getByRole("button", { name: "Create PNG" }).hasAttribute("disabled")).toBe(true);
  fireEvent.click(hourChip(3));
  expect(screen.getByRole("button", { name: "Create PNG" }).hasAttribute("disabled")).toBe(false);
  fireEvent.click(screen.getByRole("button", { name: "Animation" }));
  expect(screen.getByRole("combobox", { name: "Time per forecast hour" })).toBeTruthy();
  expect(screen.getByRole("button", { name: "Create GIF" })).toBeTruthy();
  expect(screen.getByRole("button", { name: "Create WebP" })).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Create PNG" })).toBeNull();
  view.unmount(); queryClient.clear(); anchor.remove();
});

it("exports the picked hour as PNG, not the timeline hour", () => {
  Object.defineProperty(URL, "createObjectURL", { configurable: true, value: vi.fn(() => "blob:forecast") });
  Object.defineProperty(URL, "revokeObjectURL", { configurable: true, value: vi.fn() });
  const { product, context } = forecastFixture();
  actions.exportForecast.mockResolvedValue(new Blob(["PNG"], { type: "image/png" }));
  const anchor = document.createElement("button"); document.body.append(anchor);
  const { view, queryClient } = renderWithBackend(<ForecastExportDialog anchor={anchor} context={context} product={product} panel={0} onClose={vi.fn()} />, createTransport());
  fireEvent.click(screen.getByRole("button", { name: "Image" }));
  fireEvent.click(screen.getByRole("button", { name: "Clear" }));
  fireEvent.click(hourChip(3));
  fireEvent.click(screen.getByRole("button", { name: "Create PNG" }));
  expect(actions.exportForecast).toHaveBeenCalledWith(expect.objectContaining({ format: "png", hours: [3], width: 1920, height: 1080 }), expect.anything(), expect.anything(), expect.any(AbortSignal), expect.any(HTMLCanvasElement), expect.any(Function));
  view.unmount(); queryClient.clear(); anchor.remove();
});

it("exports one PNG per selected hour at the batch byte limit", async () => {
  Object.defineProperty(URL, "createObjectURL", { configurable: true, value: vi.fn(() => "blob:forecast") });
  Object.defineProperty(URL, "revokeObjectURL", { configurable: true, value: vi.fn() });
  const { product, context } = forecastFixture();
  const png = new Blob(["PNG"], { type: "image/png" });
  Object.defineProperty(png, "size", { value: 64 * 1024 ** 2 });
  actions.exportForecast.mockResolvedValue(png);
  const anchor = document.createElement("button"); document.body.append(anchor);
  const { view, queryClient } = renderWithBackend(<ForecastExportDialog anchor={anchor} context={context} product={product} panel={0} onClose={vi.fn()} />, createTransport());
  fireEvent.click(screen.getByRole("button", { name: "Image" }));
  fireEvent.click(screen.getByRole("button", { name: "Clear" }));
  fireEvent.click(hourChip(2));
  fireEvent.click(hourChip(5));
  fireEvent.click(screen.getByRole("button", { name: "Create PNG" }));
  await waitFor(() => { expect(actions.exportForecast).toHaveBeenCalledTimes(2); });
  expect(actions.exportForecast.mock.calls[0]?.[0]).toMatchObject({ format: "png", hours: [2] });
  expect(actions.exportForecast.mock.calls[1]?.[0]).toMatchObject({ format: "png", hours: [5] });
  expect(await screen.findByRole("link", { name: "Save F002" })).toBeTruthy();
  expect(screen.getByRole("link", { name: "Save F005" })).toBeTruthy();
  expect(screen.getByRole("button", { name: "Save all" })).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Copy PNG" })).toBeNull();
  expect(screen.queryByRole("link", { name: "Save PNG" })).toBeNull();
  view.unmount(); queryClient.clear(); anchor.remove();
});

it("stops the remaining captures when a PNG batch exceeds the byte limit", async () => {
  const { product, context } = forecastFixture();
  const largePng = new Blob(["PNG"], { type: "image/png" });
  Object.defineProperty(largePng, "size", { value: 64 * 1024 ** 2 });
  actions.exportForecast.mockResolvedValueOnce(largePng).mockResolvedValueOnce(largePng)
    .mockResolvedValue(new Blob(["PNG"], { type: "image/png" }));
  const anchor = document.createElement("button"); document.body.append(anchor);
  const { view, queryClient } = renderWithBackend(<ForecastExportDialog anchor={anchor} context={context} product={product} panel={0} onClose={vi.fn()} />, createTransport());
  fireEvent.click(screen.getByRole("button", { name: "Image" }));
  fireEvent.click(screen.getByRole("button", { name: "Clear" }));
  for (const hour of [2, 5, 6, 7]) fireEvent.click(hourChip(hour));
  fireEvent.click(screen.getByRole("button", { name: "Create PNG" }));
  expect((await screen.findByRole("alert")).textContent).toContain("128 MiB");
  expect(actions.exportForecast.mock.calls.map(([options]) => options.hours)).toEqual([[2], [5], [6]]);
  expect(screen.queryByRole("button", { name: "Save all" })).toBeNull();
  view.unmount(); queryClient.clear(); anchor.remove();
});

it("resets the hour selection and keeps the mode when reopened", () => {
  const { product, context } = forecastFixture();
  const anchor = document.createElement("button"); document.body.append(anchor);
  const dialog = <ForecastExportDialog anchor={anchor} context={context} product={product} panel={0} onClose={vi.fn()} />;
  const first = renderWithBackend(dialog, createTransport());
  fireEvent.click(screen.getByRole("button", { name: "Image" }));
  fireEvent.click(screen.getByRole("button", { name: "Clear" }));
  fireEvent.click(hourChip(17));
  first.view.unmount(); first.queryClient.clear();
  const reopened = renderWithBackend(dialog, createTransport());
  expect(screen.getByRole("button", { name: "Image" }).getAttribute("aria-pressed")).toBe("true");
  expect(hourChip(17).checked).toBe(false);
  expect(hourChip(0).checked).toBe(true);
  reopened.view.unmount(); reopened.queryClient.clear(); anchor.remove();
});

it("keeps create PNG disabled while a panel has no model field", () => {
  useMapStore.getState().setLayerVisible("model-field", false);
  const { product, context } = forecastFixture();
  const anchor = document.createElement("button"); document.body.append(anchor);
  const { view, queryClient } = renderWithBackend(<ForecastExportDialog anchor={anchor} context={context} product={product} panel={0} onClose={vi.fn()} />, createTransport());
  fireEvent.click(screen.getByRole("button", { name: "Image" }));
  expect(screen.getByRole("button", { name: "Create PNG" }).hasAttribute("disabled")).toBe(true);
  view.unmount(); queryClient.clear(); anchor.remove();
});

it("defaults the selection to the first available hours when the current hour is out of range", () => {
  const inventory = parseMapCatalog(catalog);
  const base = defaultProductFor(inventory, 0);
  const context = resolveForecast(parseModelCatalog(models).models, inventory, { modelKey: "hrrr", runTime: null, forecastHour: 0 });
  if (context === null || base === undefined) throw new Error("Forecast fixture missing");
  const product = { ...base, minimumForecastHour: 1 };
  const anchor = document.createElement("button"); document.body.append(anchor);
  const { view, queryClient } = renderWithBackend(<ForecastExportDialog anchor={anchor} context={context} product={product} panel={0} onClose={vi.fn()} />, createTransport());
  fireEvent.click(screen.getByRole("button", { name: "Image" }));
  expect(screen.queryByRole("checkbox", { name: "Export forecast hour 0" })).toBeNull();
  expect(hourChip(1).checked).toBe(true);
  expect(screen.getByRole("button", { name: "Create PNG" }).hasAttribute("disabled")).toBe(false);
  view.unmount(); queryClient.clear(); anchor.remove();
});

it("keeps a finished result when the active mode button is clicked again", async () => {
  Object.defineProperty(URL, "createObjectURL", { configurable: true, value: vi.fn(() => "blob:forecast") });
  Object.defineProperty(URL, "revokeObjectURL", { configurable: true, value: vi.fn() });
  const { product, context } = forecastFixture();
  actions.exportForecast.mockResolvedValue(new Blob(["PNG"], { type: "image/png" }));
  const anchor = document.createElement("button"); document.body.append(anchor);
  const { view, queryClient } = renderWithBackend(<ForecastExportDialog anchor={anchor} context={context} product={product} panel={0} onClose={vi.fn()} />, createTransport());
  fireEvent.click(screen.getByRole("button", { name: "Image" }));
  fireEvent.click(screen.getByRole("button", { name: "Clear" }));
  fireEvent.click(hourChip(0));
  fireEvent.click(screen.getByRole("button", { name: "Create PNG" }));
  expect(await screen.findByRole("link", { name: "Save PNG" })).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Image" }));
  expect(screen.getByRole("link", { name: "Save PNG" })).toBeTruthy();
  view.unmount(); queryClient.clear(); anchor.remove();
});

it("disables the mode switch while an export is running", () => {
  const { product, context } = forecastFixture();
  actions.exportForecast.mockReturnValue(new Promise(() => {}));
  const anchor = document.createElement("button"); document.body.append(anchor);
  const { view, queryClient } = renderWithBackend(<ForecastExportDialog anchor={anchor} context={context} product={product} panel={0} onClose={vi.fn()} />, createTransport());
  fireEvent.click(screen.getByRole("button", { name: "Create GIF" }));
  expect(screen.getByRole("button", { name: "Image" }).hasAttribute("disabled")).toBe(true);
  expect(screen.getByRole("button", { name: "Animation" }).hasAttribute("disabled")).toBe(true);
  view.unmount(); queryClient.clear(); anchor.remove();
});

it("tracks the last drawn hour while the next is captured, and cancels without a stale download", async () => {
  const { product, context } = forecastFixture();
  const anchor = document.createElement("button");
  document.body.append(anchor);
  actions.exportForecast.mockImplementation((_options, _client, _queries, signal) =>
    new Promise((_resolve, reject) => { signal.addEventListener("abort", () => { reject(new Error("Stopped")); }); }));
  const { view, queryClient } = renderWithBackend(<ForecastExportDialog anchor={anchor} context={context} product={product} panel={0} onClose={vi.fn()} />, createTransport());
  fireEvent.click(screen.getByRole("button", { name: "Clear" }));
  fireEvent.click(hourChip(2));
  fireEvent.click(hourChip(5));
  expect(screen.getByRole("status").textContent).toContain("2 frames · 1.5 s loop");
  fireEvent.click(screen.getByRole("button", { name: "Create WebP" }));
  const call = actions.exportForecast.mock.calls[0];
  if (!call) throw new Error("Export did not start");
  expect(screen.getByRole("status").textContent).toBe("Preparing export…");
  const frame = screen.getByLabelText<HTMLCanvasElement>("Export frame preview");
  act(() => { call[5]({ phase: "loading", done: 1, total: 2, hour: 2 }); });
  expect(frame.hidden).toBe(true);
  act(() => { call[5]({ phase: "capturing", done: 1, total: 2, hour: 5 }); });
  expect(frame.hidden).toBe(false);
  expect(screen.getByRole("region", { name: "Forecast export preview" }).textContent).toContain("F002");
  expect(screen.getByRole("status").textContent).toContain("Capturing maps · F005");
  expect(screen.getByRole<HTMLProgressElement>("progressbar", { name: "Capturing maps" }).value).toBe(1);
  fireEvent.click(screen.getByRole("button", { name: "Cancel export" }));
  expect(call[3].aborted).toBe(true);
  await screen.findByText("Export cancelled");
  expect(screen.queryByRole("link")).toBeNull();
  expect(screen.queryByRole("alert")).toBeNull();
  expect(screen.queryByRole("progressbar")).toBeNull();
  expect(frame.hidden).toBe(true);
  expect(hourChip(5).checked).toBe(true);
  view.unmount(); queryClient.clear(); anchor.remove();
});

it.each(["GIF", "WebP"])("shows a failed %s capture once and clears the error when the same hours succeed", async (format) => {
  const { product, context } = forecastFixture();
  const anchor = document.createElement("button");
  document.body.append(anchor);
  Object.defineProperty(URL, "createObjectURL", { configurable: true, value: vi.fn(() => "blob:result") });
  Object.defineProperty(URL, "revokeObjectURL", { configurable: true, value: vi.fn() });
  actions.exportForecast.mockRejectedValueOnce(new Error("Map changed at F002.")).mockResolvedValue(new Blob(["image"]));
  const { view, queryClient } = renderWithBackend(<ForecastExportDialog anchor={anchor} context={context} product={product} panel={0} onClose={vi.fn()} />, createTransport());
  const create = screen.getByRole("button", { name: `Create ${format}` });
  fireEvent.click(create);
  const error = await screen.findByRole("alert");
  expect(error.textContent).toContain(`${format} export failed`);
  expect(error.textContent).toContain("Map changed at F002.");
  expect(screen.queryByRole("link")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: `Create ${format}` }));
  expect(await screen.findByRole("link", { name: `Save ${format}` })).toBeTruthy();
  expect(screen.queryByRole("button", { name: `Create ${format}` })).toBeNull();
  expect(screen.queryByRole("alert")).toBeNull();
  expect(actions.exportForecast.mock.calls[1]?.[0].hours).toEqual(actions.exportForecast.mock.calls[0]?.[0].hours);
  fireEvent.click(screen.getByRole("button", { name: "Create again" }));
  expect(actions.exportForecast.mock.calls[2]?.[0]).toEqual(actions.exportForecast.mock.calls[1]?.[0]);
  await screen.findByRole("link", { name: `Save ${format}` });
  fireEvent.click(hourChip(2));
  expect(screen.queryByRole("link", { name: `Save ${format}` })).toBeNull();
  expect(screen.getByRole("button", { name: `Create ${format}` })).toBeTruthy();
  view.unmount(); queryClient.clear(); anchor.remove();
});
