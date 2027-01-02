// @vitest-environment jsdom
import catalog from "@contracts/public/map/catalog.json";
import models from "@contracts/public/soundings/models.catalog.json";
import stations from "@contracts/public/stations.catalog.full.json";
import sites from "@contracts/public/map/radar-sites.json";
import places from "@contracts/public/map/places.json";
import surfaceFixture from "@contracts/public/map/surface.json";
import { QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, expect, it, vi } from "vitest";
import { BackendProvider } from "../lib/backend/BackendProvider";
import { BackendClient } from "../lib/backend/client";
import { createQueryClient } from "../lib/backend/queryOptions";
import type { CommandName, Transport } from "../lib/backend/transport";
import { useForecastStore } from "../stores/forecastStore";
import { useLiveTrackingStore } from "../stores/liveTrackingStore";
import { useMapStore } from "../stores/mapStore";
import { defaultLayerStates, type SceneData } from "./layers/registry";
import { usePanelScene } from "./panelScene";
import type { MapRuntime } from "./runtime/MapRuntime";

const savedMap = useMapStore.getState();
const savedLive = useLiveTrackingStore.getState();
const savedForecast = useForecastStore.getState();
afterEach(() => { cleanup(); useMapStore.setState(savedMap); useLiveTrackingStore.setState(savedLive); useForecastStore.setState(savedForecast); });

it("refetches failed surface observations when retry is invoked", async () => {
  const layers = defaultLayerStates();
  layers["surface-plots"].visible = true;
  useMapStore.setState({ view: "map", activePanel: 0, layers });
  useLiveTrackingStore.setState({ now: Date.parse("2026-10-04T21:00:00Z"), selectedTime: null });
  useForecastStore.setState({ modelKey: "hrrr", runTime: "2026-10-04T18:00:00Z", forecastHour: 3 });

  let surfaceCalls = 0;
  const replies: Partial<Record<CommandName, unknown>> = {
    get_map_catalog: catalog, get_model_catalog: models, get_station_catalog: stations,
    get_radar_sites: sites, get_place_labels: places,
  };
  const transport: Transport = {
    call: (command) => {
      if (command === "get_latest_surface_plots") {
        surfaceCalls += 1;
        return surfaceCalls === 1 ? Promise.reject(new Error("surface error")) : Promise.resolve(surfaceFixture);
      }
      return Promise.resolve(replies[command]);
    },
    listen: () => Promise.resolve(() => undefined),
  };
  const queryClient = createQueryClient();
  const client = new BackendClient(transport);
  const wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={queryClient}><BackendProvider client={client}>{children}</BackendProvider></QueryClientProvider>
  );
  const scene: Partial<SceneData> = {};
  const runtime = { setScene: (data: Partial<SceneData>) => { Object.assign(scene, data); }, setStations: vi.fn() } as unknown as MapRuntime;
  const hook = renderHook(() => usePanelScene(runtime, 0), { wrapper });
  try {
    await waitFor(() => { expect(hook.result.current.issues.map((issue) => issue.title)).toContain("Surface observations unavailable"); });
    act(() => { hook.result.current.issues.find(({ layer }) => layer === "surface")?.retry(); });
    await waitFor(() => { expect(surfaceCalls).toBe(2); expect(hook.result.current.issues.map((issue) => issue.title)).not.toContain("Surface observations unavailable"); });
  } finally {
    hook.unmount();
    queryClient.clear();
  }
});
