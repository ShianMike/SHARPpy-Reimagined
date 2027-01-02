import { renderHook } from "@testing-library/react";
import { vi } from "vitest";
import { BackendClient } from "../lib/backend/client";
import { createQueryClient } from "../lib/backend/queryOptions";
import type { Transport } from "../lib/backend/transport";
import type { SceneData } from "../map/layers/registry";
import { usePanelScene } from "../map/panelScene";
import type { MapRuntime } from "../map/runtime/MapRuntime";
import { backendWrapper } from "./backendHarness";

export function mountPanelScene(transport: Transport, panel: number) {
  const queryClient = createQueryClient();
  const wrapper = backendWrapper(queryClient, new BackendClient(transport));
  const scene: Partial<SceneData> = {};
  const runtime = {
    setScene: (patch: Partial<SceneData>) => { Object.assign(scene, patch); },
    setStations: vi.fn(),
  } as unknown as MapRuntime;
  const hook = renderHook(() => usePanelScene(runtime, panel), { wrapper });
  return { queryClient, scene, hook };
}
