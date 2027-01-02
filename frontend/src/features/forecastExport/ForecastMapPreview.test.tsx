// @vitest-environment jsdom
import catalog from "@contracts/public/map/catalog.json";
import models from "@contracts/public/soundings/models.catalog.json";
import { act, cleanup, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createTransport } from "../../lib/backend/fixtureTransport";
import { mapKeys } from "../../lib/backend/queryOptions";
import { parseMapCatalog } from "../../lib/contracts/map";
import { parseModelCatalog } from "../../lib/contracts/soundings";
import { mapCaptureSources, type MapCaptureSource } from "../../map/runtime/mapCapture";
import { renderWithBackend } from "../../test/backendHarness";
import { resolveForecast } from "../forecast/useForecast";
import { ForecastMapPreview } from "./ForecastMapPreview";
import { composeForecast } from "./forecastComposition";

vi.mock("./forecastComposition", () => ({ composeForecast: vi.fn() }));

const drawImage = vi.fn<(image: HTMLCanvasElement, x: number, y: number) => void>();
beforeEach(() => {
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({ drawImage } as unknown as CanvasRenderingContext2D);
});
afterEach(() => {
  cleanup();
  mapCaptureSources.clear();
  vi.clearAllMocks();
  vi.restoreAllMocks();
});

function preview(count = 1) {
  const inventory = parseMapCatalog(catalog), product = inventory.products[0];
  const context = resolveForecast(parseModelCatalog(models).models, inventory, { modelKey: "hrrr", runTime: null, forecastHour: 0 });
  if (context === null || product === undefined) throw new Error("Forecast fixture missing");
  const panels = Array.from({ length: count }, (_, panel) => ({ panel, product, productKey: product.key + "-" + String(panel) }));
  const captureFrame = vi.fn<MapCaptureSource["captureFrame"]>().mockImplementation(() => Promise.resolve(document.createElement("canvas")));
  panels.forEach(({ panel }) => { mapCaptureSources.set(panel, { captureFrame, attribution: () => "Basemap" }); });
  const transport = createTransport();
  const call = vi.spyOn(transport, "call");
  const show = (paused = false, drawing = false, hour = 0) =>
    <ForecastMapPreview context={{ ...context, hour }} panels={panels} selected={[0, 3]} paused={paused} drawing={drawing} />;
  const { queryClient, view } = renderWithBackend(show(), transport);
  const cache = (panel: number, hour = 0, actual = hour) => {
    const key = product.key + "-" + String(panel);
    act(() => {
      queryClient.setQueryData(mapKeys.field(key, context.run, hour, context.model.key), {
        product: key, forecastHour: actual, runTime: context.run, validTime: context.validTime, attribution: "Model",
      });
    });
  };
  return { view, show, cache, captureFrame, call };
}

it("waits for a matching field and never downloads or relabels another hour", async () => {
  const { view, show, cache, captureFrame, call } = preview();
  cache(0, 1);
  cache(0, 0, 4);
  expect(captureFrame).not.toHaveBeenCalled();
  cache(0);
  const canvas = screen.getByLabelText<HTMLCanvasElement>("Current map at F000");
  await waitFor(() => { expect(canvas.hidden).toBe(false); });
  const composed = vi.mocked(composeForecast).mock.calls[0];
  expect(composed?.[1].frame).toMatchObject({ attribution: "Model", basemapAttribution: "Basemap", forecastHour: 0 });
  expect(composed?.[2]).toMatchObject({ width: 1280, height: 720 });
  view.rerender(show());
  cache(0, 8);
  expect(captureFrame).toHaveBeenCalledTimes(1);
  view.rerender(show(false, false, 2));
  expect(screen.getByLabelText<HTMLCanvasElement>("Current map at F002").hidden).toBe(true);
  expect(call).not.toHaveBeenCalled();
});

it("waits for the whole layout and places the four panels in map order", async () => {
  const { cache, captureFrame } = preview(4);
  [2, 1, 0].forEach(index => { cache(index); });
  expect(captureFrame).not.toHaveBeenCalled();
  cache(3);
  await waitFor(() => { expect(drawImage).toHaveBeenCalledTimes(4); });
  expect(drawImage.mock.calls.map(args => args.slice(1))).toEqual([[0, 0], [640, 0], [0, 360], [640, 360]]);
  expect(captureFrame.mock.calls.map(([request]) => request.product.slice(-1))).toEqual(["0", "1", "2", "3"]);
});

it("reserves drawings for the labelled export and releases an interrupted capture", async () => {
  const { view, show, cache, captureFrame } = preview();
  view.rerender(show(false, true));
  cache(0);
  expect(screen.getByText(/disclaimer/u)).toBeTruthy();
  expect(view.container.querySelectorAll("time")).toHaveLength(2);
  expect(captureFrame).not.toHaveBeenCalled();
  let finish: (image: HTMLCanvasElement) => void = () => undefined;
  const pending = new Promise<HTMLCanvasElement>((resolve) => { finish = resolve; });
  captureFrame.mockReturnValueOnce(pending);
  view.rerender(show());
  const signal = captureFrame.mock.calls[0]?.[1];
  expect(signal?.aborted).toBe(false);
  view.rerender(show(true));
  expect(signal?.aborted).toBe(true);
  const image = document.createElement("canvas");
  await act(async () => { finish(image); await pending; });
  expect(image.width).toBe(0);
  expect(drawImage).not.toHaveBeenCalled();
  expect(composeForecast).not.toHaveBeenCalled();
});

it("keeps export usable if the map snapshot fails", async () => {
  const { cache, captureFrame } = preview();
  captureFrame.mockRejectedValueOnce(new Error("Map replaced"));
  cache(0);
  await waitFor(() => { expect(captureFrame).toHaveBeenCalledTimes(1); });
  expect(await screen.findByText("Preview available during export")).toBeTruthy();
  expect(screen.getByLabelText<HTMLCanvasElement>("Current map at F000").hidden).toBe(true);
});
