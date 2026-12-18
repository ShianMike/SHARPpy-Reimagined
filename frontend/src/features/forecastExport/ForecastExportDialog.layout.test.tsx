// @vitest-environment jsdom
import catalog from "@contracts/public/map/catalog.json";
import models from "@contracts/public/soundings/models.catalog.json";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createTransport } from "../../lib/backend/fixtureTransport";
import { parseMapCatalog } from "../../lib/contracts/map";
import { parseModelCatalog } from "../../lib/contracts/soundings";
import { defaultProductFor } from "../../map/panelField";
import { useAppStore } from "../../stores/appStore";
import { DEFAULT_FORECAST_EXPORT_SETTINGS } from "../../stores/forecastExportSettings";
import { useMapStore } from "../../stores/mapStore";
import { useUiStore } from "../../stores/uiStore";
import { renderWithBackend } from "../../test/backendHarness";
import { resolveForecast } from "../forecast/useForecast";
import { ForecastExportDialog } from "./ForecastExportDialog";

beforeEach(() => {
  useMapStore.getState().setPanelLayout(2);
  useMapStore.getState().setActivePanel(0);
  useMapStore.getState().setLayerVisible("model-field", true);
  useUiStore.setState({ forecastExport: DEFAULT_FORECAST_EXPORT_SETTINGS });
});

afterEach(() => {
  cleanup();
  useAppStore.setState({ platform: "browser" });
  useMapStore.setState(useMapStore.getInitialState(), true);
  useUiStore.setState({ forecastExport: DEFAULT_FORECAST_EXPORT_SETTINGS });
  vi.restoreAllMocks();
});

it("resolves later-hour supported products and scheduled forecastHours in whole-layout export", async () => {
  const inventory = parseMapCatalog(catalog);
  const first = defaultProductFor(inventory, 0);
  const context = resolveForecast(parseModelCatalog(models).models, inventory, { modelKey: "hrrr", runTime: null, forecastHour: 0 });
  if (first === undefined || context === null) throw new Error("Forecast fixture missing");

  const runFilteredCatalog = {
    ...structuredClone(catalog),
    products: catalog.products.filter((p) => p.key !== "refd-1km-ptype"),
  };
  const supportedCatalog = {
    ...structuredClone(catalog),
    products: catalog.products.map((p) =>
      p.key === "refd-1km-ptype" ? { ...p, minimumForecastHour: 1, forecastHours: [3, 6] } : p,
    ),
  };
  useMapStore.getState().setActivePanel(1);
  useMapStore.getState().setProduct("refd-1km-ptype");
  useMapStore.getState().setActivePanel(0);
  useUiStore.getState().setForecastExport({ scope: "layout" });

  const base = createTransport();
  const transport = {
    ...base,
    call: (command: Parameters<typeof base.call>[0], args?: Readonly<Record<string, unknown>>) => {
      if (command === "get_map_catalog") {
        return Promise.resolve(args?.runTime === undefined ? supportedCatalog : runFilteredCatalog);
      }
      return base.call(command, args);
    },
  };

  const anchor = document.createElement("button");
  document.body.append(anchor);
  const { view, queryClient } = renderWithBackend(
    <ForecastExportDialog anchor={anchor} context={context} product={first} panel={0} onClose={vi.fn()} />,
    transport,
  );
  try {
    await waitFor(() => {
      expect(screen.getByRole<HTMLInputElement>("checkbox", { name: "Export forecast hour 3" })).toBeTruthy();
    });
    expect(screen.queryByRole("checkbox", { name: "Export forecast hour 0" })).toBeNull();
    expect(screen.queryByRole("checkbox", { name: "Export forecast hour 1" })).toBeNull();
  } finally {
    view.unmount();
    queryClient.clear();
    anchor.remove();
  }
});

it("does not pull focus back to the trigger on outside pointer dismissal", () => {
  const inventory = parseMapCatalog(catalog);
  const first = defaultProductFor(inventory, 0);
  const context = resolveForecast(parseModelCatalog(models).models, inventory, { modelKey: "hrrr", runTime: null, forecastHour: 0 });
  if (first === undefined || context === null) throw new Error("Forecast fixture missing");

  const anchor = document.createElement("button");
  anchor.textContent = "Export trigger";
  const outside = document.createElement("button");
  outside.textContent = "Outside control";
  document.body.append(anchor, outside);
  const onClose = vi.fn();
  const { view, queryClient } = renderWithBackend(
    <ForecastExportDialog anchor={anchor} context={context} product={first} panel={0} onClose={onClose} />,
    createTransport(),
  );
  try {
    outside.focus();
    fireEvent.pointerDown(outside);
    expect(onClose).toHaveBeenCalledOnce();
    expect(document.activeElement).toBe(outside);
  } finally {
    view.unmount();
    queryClient.clear();
    anchor.remove();
    outside.remove();
  }
});
